$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$repoRoot = Split-Path -Parent $PSScriptRoot
$configPath = Join-Path $repoRoot "src-tauri/tauri.conf.json"
$releaseExe = Join-Path $repoRoot "src-tauri/target/release/clippilot.exe"
$distRoot = Join-Path $repoRoot "portable-dist"
$portableRoot = Join-Path $distRoot "ClipPilot-portable"
$version = [string](Get-Content -Raw $configPath | ConvertFrom-Json).version
$zipPath = Join-Path $distRoot "ClipPilot-portable-$version-win-x64.zip"

Push-Location $repoRoot
try {
    npm run tauri build -- --no-bundle
    if (-not (Test-Path -LiteralPath $releaseExe -PathType Leaf)) {
        throw "Release executable was not produced: $releaseExe"
    }

    if (Test-Path -LiteralPath $portableRoot) {
        Remove-Item -LiteralPath $portableRoot -Recurse -Force
    }
    if (Test-Path -LiteralPath $zipPath) {
        Remove-Item -LiteralPath $zipPath -Force
    }

    $directories = @(
        (Join-Path $portableRoot "config"),
        (Join-Path $portableRoot "data"),
        (Join-Path $portableRoot "assets/clipboard-images"),
        (Join-Path $portableRoot "logs")
    )
    New-Item -ItemType Directory -Force -Path $directories | Out-Null
    Copy-Item -LiteralPath $releaseExe -Destination (Join-Path $portableRoot "ClipPilot.exe")
    @"
ClipPilot portable $version

Keep ClipPilot.exe with config, data, assets, and logs in the same folder.
ClipPilot does not move runtime data to a user profile directory.
If the folder is not writable, move the whole portable folder and retry.
Windows WebView2 Runtime is required by the Tauri desktop shell.
"@ | Set-Content -LiteralPath (Join-Path $portableRoot "README.txt") -Encoding ascii

    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $portableRootPrefix = $portableRoot + [char]0x5c
    function Get-PortableRelativePath {
        param([string]$ItemPath)

        if (-not (
                $ItemPath.Equals($portableRoot, [System.StringComparison]::OrdinalIgnoreCase) -or
                $ItemPath.StartsWith($portableRootPrefix, [System.StringComparison]::OrdinalIgnoreCase)
            )) {
            throw "Portable archive item is outside the portable root: $ItemPath"
        }

        $relativePath = $ItemPath.Substring($portableRoot.Length)
        if ($relativePath.Length -gt 0 -and (
                $relativePath[0] -eq [char]0x5c -or
                $relativePath[0] -eq [char]0x2f
            )) {
            $relativePath = $relativePath.Substring(1)
        }

        return $relativePath.Replace([char]0x5c, '/')
    }

    $archive = [System.IO.Compression.ZipFile]::Open(
        $zipPath,
        [System.IO.Compression.ZipArchiveMode]::Create
    )
    try {
        foreach ($directory in $directories) {
            $relativeDirectory = (Get-PortableRelativePath $directory) + '/'
            $archive.CreateEntry($relativeDirectory) | Out-Null
        }

        foreach ($file in Get-ChildItem -LiteralPath $portableRoot -File -Recurse) {
            $relativeFile = Get-PortableRelativePath $file.FullName
            [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive,
                $file.FullName,
                $relativeFile,
                [System.IO.Compression.CompressionLevel]::Optimal
            ) | Out-Null
        }
    }
    finally {
        $archive.Dispose()
    }

    $expectedArchiveEntries = @(
        'config/',
        'data/',
        'assets/clipboard-images/',
        'logs/',
        'ClipPilot.exe',
        'README.txt'
    )
    $archive = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        $actualArchiveEntries = @(
            $archive.Entries | ForEach-Object {
                $_.FullName.Replace([char]0x5c, '/')
            }
        )
    }
    finally {
        $archive.Dispose()
    }

    $missingArchiveEntries = @(
        $expectedArchiveEntries | Where-Object { $_ -notin $actualArchiveEntries }
    )
    $unexpectedArchiveEntries = @(
        $actualArchiveEntries | Where-Object { $_ -notin $expectedArchiveEntries }
    )
    if ($missingArchiveEntries.Count -gt 0 -or $unexpectedArchiveEntries.Count -gt 0) {
        throw "Portable archive contents are invalid. Missing: $($missingArchiveEntries -join ', '); Unexpected: $($unexpectedArchiveEntries -join ', ')"
    }

    Write-Output "Portable directory: $portableRoot"
    Write-Output "Portable archive:   $zipPath"
}
finally {
    Pop-Location
}
