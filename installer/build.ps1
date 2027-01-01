param([string]$CertificateThumbprint, [string]$TimestampUrl)
function Set-ReleaseSignature([string]$File) {
    if (!$CertificateThumbprint) { return }
    if ($CertificateThumbprint -notmatch '^[0-9a-fA-F]{40}$' -or $TimestampUrl -notmatch '^https?://') { throw 'Provide a certificate thumbprint and RFC 3161 timestamp URL' }
    & signtool.exe sign /sha1 $CertificateThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $File
    if ($LASTEXITCODE) { throw "Signing failed for $File" }
    & signtool.exe verify /pa /v $File
    if ($LASTEXITCODE) { throw "Verification failed for $File" }
}
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Push-Location (Split-Path $PSScriptRoot)
try {
    $manifest = (cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json)
    if ($LASTEXITCODE) { throw 'Cannot read the locked package version' }
    $version = $manifest.packages[0].version
    $releaseName = "Early-Access-LOQVerse-0.2-x64"
    if ((Get-FileHash 'third_party\pawnio\IntelMSR.bin' -Algorithm SHA256).Hash -ne '30A5A302283DE1E080DFEE99E686ECA91D7E53E911095CB91A320FB961F1CE12') { throw 'Pinned PawnIO module hash mismatch' }
    cargo test --locked
    if ($LASTEXITCODE) { throw 'Tests failed' }
    cargo build --release --locked --bins
    if ($LASTEXITCODE) { throw 'Release build failed' }
    Set-ReleaseSignature 'target\release\loq-verse.exe'
    Set-ReleaseSignature 'target\release\loq-verse-helper.exe'
    $zip = 'target\wix.zip'
    if (!(Test-Path $zip)) {
        Invoke-WebRequest -UseBasicParsing 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' -OutFile $zip
    }
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne '6AC824E1642D6F7277D0ED7EA09411A508F6116BA6FAE0AA5F2C7DAA2FF43D31') {
        throw 'WiX download did not match the pinned release'
    }
    Expand-Archive $zip target\wix -Force
    $license = (Get-Content -Raw COPYING).Replace('\','\\').Replace('{','\{').Replace('}','\}').Replace([string][char]13,'').Replace([string][char]10,'\par ')
    Set-Content -Encoding ascii -LiteralPath target\license.rtf -Value ('{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\f0\fs18 '+$license+'}')
    & target\wix\candle.exe -nologo -arch x64 -ext target\wix\WixUtilExtension.dll -ext target\wix\WixUIExtension.dll "-dVersion=$version" -out target\LoqVerse.wixobj installer\LoqVerse.wxs
    if ($LASTEXITCODE) { throw 'WiX compilation failed' }
    & target\wix\light.exe -nologo -spdb -ext target\wix\WixUtilExtension.dll -ext target\wix\WixUIExtension.dll -out "target\release\$releaseName.msi" target\LoqVerse.wixobj
    if ($LASTEXITCODE) { throw 'WiX linking failed' }
    $name = "$releaseName.msi"
    Set-ReleaseSignature "target\release\$name"
    $out = "dist\$version\$releaseName"
    New-Item -ItemType Directory -Path $out -Force | Out-Null
    Copy-Item -LiteralPath "target\release\$name" -Destination $out
    $hash = (Get-FileHash "$out\$name" -Algorithm SHA256).Hash
    "$hash  $name" | Set-Content "$out\SHA256SUMS.txt" -Encoding ascii
    Write-Output "Release files in $out"
} finally {
    Pop-Location
}
