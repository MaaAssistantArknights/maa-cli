# Run with pwsh -File tests/install.ps1. Stop at the asset request, before installation.
$ErrorActionPreference = "Stop"
$env:PROCESSOR_ARCHITECTURE = "AMD64"

function Invoke-WebRequest {
    param($Uri, $OutFile, [switch]$UseBasicParsing)
    if ($Uri -like "*/version/nightly.txt") {
        return @{ Content = @"
VERSION=0.8.0-nightly.123+sha.abcdef
TAG=nightly
X86_64_PC_WINDOWS_MSVC_NAME=maa.zip
X86_64_PC_WINDOWS_MSVC_SHA256=unused
"@ }
    }
    $requests.Add($Uri)
    throw "Stop before downloading"
}

foreach ($channel in "nightly", "alpha") {
    $requests = [System.Collections.Generic.List[string]]::new()
    & "$PSScriptRoot/../install.ps1" -Channel $channel 6>$null
    if (($requests -join ", ") -cne "https://github.com/MaaAssistantArknights/maa-cli/releases/download/nightly/maa.zip") {
        throw "Unexpected request for ${channel}: $requests"
    }
}
