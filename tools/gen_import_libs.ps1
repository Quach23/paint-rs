# Генерация импорт-библиотек для системных DLL Windows.
#
# Зачем: тулчейн x86_64-pc-windows-gnullvm не поставляется с Windows SDK,
# а некоторым крейтам (glutin -> opengl32, clipboard-win -> shell32/gdi32 и т.п.)
# нужны классические import-библиотеки. Скрипт читает таблицу экспорта из
# соответствующей DLL в C:\Windows\System32 и с помощью rust-lld делает
# из неё COFF import library (lib<name>.a), которую понимает линкер MinGW-флейвора.
#
# Запуск (из папки paint-rs):
#   powershell -NoProfile -ExecutionPolicy Bypass -File .\tools\gen_import_libs.ps1
param(
    [string[]]$Dlls = @('opengl32', 'shell32', 'gdi32', 'advapi32'),
    [string]$OutDir = (Join-Path $PSScriptRoot '..\vendor\windows-import-libs')
)

$ErrorActionPreference = 'Stop'
$lld = Join-Path $env:USERPROFILE '.rustup\toolchains\stable-x86_64-pc-windows-gnullvm\lib\rustlib\x86_64-pc-windows-gnullvm\bin\rust-lld.exe'
if (-not (Test-Path -LiteralPath $lld)) { throw "rust-lld не найден: $lld" }
$OutDir = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("paint-rs-implib-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $tmp | Out-Null

function Get-PeExports([string]$Path) {
    $b = [IO.File]::ReadAllBytes($Path)
    $pe = [BitConverter]::ToInt32($b, 0x3C)
    $nsec = [BitConverter]::ToUInt16($b, $pe + 6)
    $optSize = [BitConverter]::ToUInt16($b, $pe + 20)
    $opt = $pe + 24
    $magic = [BitConverter]::ToUInt16($b, $opt)
    $dd = if ($magic -eq 0x20b) { $opt + 112 } else { $opt + 96 }
    $expRva = [BitConverter]::ToUInt32($b, $dd)
    if ($expRva -eq 0) { return @() }

    $secs = @()
    $secOff = $opt + $optSize
    for ($i = 0; $i -lt $nsec; $i++) {
        $s = $secOff + $i * 40
        $vsize = [BitConverter]::ToUInt32($b, $s + 8)
        $vaddr = [BitConverter]::ToUInt32($b, $s + 12)
        $rawsize = [BitConverter]::ToUInt32($b, $s + 16)
        $rawptr = [BitConverter]::ToUInt32($b, $s + 20)
        $secs += , @($vaddr, [Math]::Max($vsize, $rawsize), $rawptr)
    }
    $rvaToOff = {
        param([uint32]$rva)
        foreach ($sec in $secs) {
            if ($rva -ge $sec[0] -and $rva -lt ($sec[0] + $sec[1])) {
                return [int]($rva - $sec[0] + $sec[2])
            }
        }
        throw "RVA 0x$('{0:X}' -f $rva) вне секций"
    }

    $eo = & $rvaToOff $expRva
    $nnames = [BitConverter]::ToUInt32($b, $eo + 24)
    $namesRva = [BitConverter]::ToUInt32($b, $eo + 32)
    $namesOff = & $rvaToOff $namesRva
    $res = New-Object System.Collections.Generic.List[string]
    for ($i = 0; $i -lt $nnames; $i++) {
        $nameRva = [BitConverter]::ToUInt32($b, $namesOff + $i * 4)
        $no = & $rvaToOff $nameRva
        $end = $no
        while ($b[$end] -ne 0) { $end++ }
        $name = [Text.Encoding]::ASCII.GetString($b, $no, $end - $no)
        if ($name -match '^[A-Za-z_][A-Za-z0-9_]*$') { $res.Add($name) }
    }
    return $res.ToArray()
}

try {
    foreach ($dll in $Dlls) {
        $sys = Join-Path $env:WINDIR "System32\$dll.dll"
        if (-not (Test-Path -LiteralPath $sys)) { throw "DLL не найдена: $sys" }
        $exports = @(Get-PeExports $sys)
        $def = Join-Path $tmp "$dll.def"
        $lines = New-Object System.Collections.Generic.List[string]
        $lines.Add("LIBRARY $dll.dll")
        $lines.Add('EXPORTS')
        foreach ($e in $exports) { $lines.Add("    $e") }
        [IO.File]::WriteAllLines($def, $lines, [Text.Encoding]::ASCII)

        $out = Join-Path $OutDir "lib$dll.a"
        & $lld -flavor link /lib /nologo "/def:$def" "/out:$out" /machine:x64 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "rust-lld не смог собрать импорт-библиотеку для $dll" }
        $size = (Get-Item -LiteralPath $out).Length
        Write-Host ("lib{0}.a <- {1} экспортов ({2:N0} байт)" -f $dll, $exports.Count, $size)
    }
}
finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
