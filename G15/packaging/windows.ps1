param([string]$BinDir='target/release',[string]$Output='target/packages',[string]$WixDir='')
$ErrorActionPreference = 'Stop'
Push-Location "$PSScriptRoot/.."
try {
    $bin = (Resolve-Path $BinDir).Path
    $out = (New-Item -ItemType Directory -Force $Output).FullName
    $work = (New-Item -ItemType Directory -Force "$bin/msi").FullName
    if (!$WixDir) {
        $WixDir = "$work/wix"
        Invoke-WebRequest 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' -OutFile "$work/wix.zip"
        if ((Get-FileHash "$work/wix.zip").Hash -ne '6AC824E1642D6F7277D0ED7EA09411A508F6116BA6FAE0AA5F2C7DAA2FF43D31') { throw 'Unexpected WiX digest' }
        Expand-Archive "$work/wix.zip" $WixDir -Force
    }
    $icon = Get-ChildItem "$bin/build" -Filter play.ico -Recurse | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if (!$icon) { throw 'Build the desktop first' }
    $version = (& "$bin/g15ctl.exe" --version).Split(' ')[1]
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid version' }
    $license = (Get-Content ../LICENSE) -join '\par '
    "{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\fs20 $license}" | Set-Content "$work/license.rtf" -Encoding ascii
    & "$WixDir/candle.exe" -nologo -arch x64 "-dVersion=$version" "-dBinDir=$bin" "-dIconPath=$($icon.FullName)" "-dLicensePath=$work/license.rtf" -out "$work/app.wixobj" packaging/windows.wxs
    if ($LASTEXITCODE) { throw 'WiX compile failed' }
    & "$WixDir/light.exe" -nologo -ext "$WixDir/WixUIExtension.dll" -spdb -out "$out/G15-Play-$version-x64.msi" "$work/app.wixobj"
    if ($LASTEXITCODE) { throw 'WiX link failed' }
} finally {
    Pop-Location
}
