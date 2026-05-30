param(
    [string]$Docx = "",
    [string]$OutDir = "",
    [switch]$KeepRunner
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
if (Get-Variable -Name PSNativeCommandUseErrorActionPreference -ErrorAction SilentlyContinue) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($Docx)) {
    throw "Usage: .\scripts\compare-docx-markdown.ps1 -Docx '<path-to-docx>'"
}
$docxPath = (Resolve-Path -LiteralPath $Docx).Path
$docxStem = [IO.Path]::GetFileNameWithoutExtension($docxPath)

if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $timestamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $OutDir = Join-Path $repoRoot "target\docx-md-rust-compare\$docxStem-$timestamp"
}

$OutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)
$runnerRoot = Join-Path $OutDir "_runner"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
New-Item -ItemType Directory -Force -Path $runnerRoot | Out-Null

function New-Candidate {
    param(
        [string]$Name,
        [string]$Note,
        [string]$Edition,
        [string[]]$Dependencies,
        [string[]]$MainRs
    )

    [PSCustomObject]@{
        Name = $Name
        Note = $Note
        Edition = $Edition
        Dependencies = $Dependencies
        MainRs = $MainRs
    }
}

$sharedHeader = @(
    'use std::{env, fs, path::PathBuf};',
    '',
    'fn input_output() -> (PathBuf, PathBuf) {',
    '    let input = PathBuf::from(env::args().nth(1).expect("missing input docx"));',
    '    let output = PathBuf::from(env::args().nth(2).expect("missing output markdown"));',
    '    (input, output)',
    '}',
    '',
    'fn write_output(output: PathBuf, markdown: String) -> Result<(), Box<dyn std::error::Error>> {',
    '    if let Some(parent) = output.parent() {',
    '        fs::create_dir_all(parent)?;',
    '    }',
    '    fs::write(output, markdown)?;',
    '    Ok(())',
    '}',
    ''
)

$candidates = @(
    (New-Candidate `
        -Name "dm2xcod" `
        -Note "The crate currently used by ListenPaper" `
        -Edition "2021" `
        -Dependencies @('dm2xcod = "0.3"') `
        -MainRs ($sharedHeader + @(
            'fn main() -> Result<(), Box<dyn std::error::Error>> {',
            '    let (input, output) = input_output();',
            '    let options = dm2xcod::ConvertOptions {',
            '        image_handling: dm2xcod::ImageHandling::Skip,',
            '        ..Default::default()',
            '    };',
            '    let converter = dm2xcod::DocxToMarkdown::new(options);',
            '    let markdown = converter.convert(&input)?;',
            '    write_output(output, markdown)',
            '}'
        )))
    (New-Candidate `
        -Name "anytomd" `
        -Note "Pure Rust multi-format to Markdown converter" `
        -Edition "2021" `
        -Dependencies @('anytomd = "1.2"') `
        -MainRs ($sharedHeader + @(
            'fn main() -> Result<(), Box<dyn std::error::Error>> {',
            '    let (input, output) = input_output();',
            '    let options = anytomd::ConversionOptions::default();',
            '    let result = anytomd::convert_file(&input, &options)?;',
            '    write_output(output, result.markdown)',
            '}'
        )))
    (New-Candidate `
        -Name "markdownify" `
        -Note "Pure Rust document to Markdown converter" `
        -Edition "2021" `
        -Dependencies @('markdownify = "0.3"') `
        -MainRs ($sharedHeader + @(
            'fn main() -> Result<(), Box<dyn std::error::Error>> {',
            '    let (input, output) = input_output();',
            '    let markdown = markdownify::MarkdownifyInput::from_path(&input)?.convert()?;',
            '    write_output(output, markdown)',
            '}'
        )))
    (New-Candidate `
        -Name "office_oxide" `
        -Note "Rust Office document library with Document::to_markdown" `
        -Edition "2021" `
        -Dependencies @('office_oxide = "0.1"') `
        -MainRs ($sharedHeader + @(
            'fn main() -> Result<(), Box<dyn std::error::Error>> {',
            '    let (input, output) = input_output();',
            '    let doc = office_oxide::Document::open(&input)?;',
            '    let markdown = doc.to_markdown();',
            '    write_output(output, markdown)',
            '}'
        )))
    (New-Candidate `
        -Name "rdocx" `
        -Note "Pure Rust DOCX library with Markdown/HTML/PDF export; MSRV 1.93+" `
        -Edition "2024" `
        -Dependencies @('rdocx = "0.1"') `
        -MainRs ($sharedHeader + @(
            'fn main() -> Result<(), Box<dyn std::error::Error>> {',
            '    let (input, output) = input_output();',
            '    let doc = rdocx::Document::open(&input)?;',
            '    let markdown = doc.to_markdown();',
            '    write_output(output, markdown)',
            '}'
        )))
)

$results = New-Object System.Collections.Generic.List[object]

function New-CargoToml {
    param([PSCustomObject]$Candidate)

    @(
        "[package]"
        "name = `"docx_md_$($Candidate.Name)_runner`""
        "version = `"0.1.0`""
        "edition = `"$($Candidate.Edition)`""
        ""
        "[dependencies]"
        $Candidate.Dependencies
    )
}

function Get-MarkdownMetrics {
    param(
        [string]$Name,
        [string]$OutputPath,
        [double]$ElapsedMs,
        [string]$Status,
        [string]$Note
    )

    if (-not (Test-Path -LiteralPath $OutputPath)) {
        return [PSCustomObject]@{
            name = $Name
            status = $Status
            score = 0
            elapsedMs = [math]::Round($ElapsedMs, 2)
            bytes = 0
            lines = 0
            headings = 0
            markdownBullets = 0
            orderedItems = 0
            englishLines = 0
            htmlTags = 0
            wordBullets = 0
            circledMarkers = 0
            output = $OutputPath
            note = $Note
        }
    }

    $text = Get-Content -Raw -Encoding utf8 -LiteralPath $OutputPath
    $lineCount = if ($text.Length -eq 0) { 0 } else { ($text -split "`r?`n").Count }
    $headings = ([regex]::Matches($text, "(?m)^#{1,6}\s+")).Count
    $markdownBullets = ([regex]::Matches($text, "(?m)^\s*[-*+]\s+")).Count
    $orderedItems = ([regex]::Matches($text, "(?m)^\s*\d+[\.\)]\s+")).Count
    $englishLines = ([regex]::Matches($text, "(?m)^(?!.*[\u4e00-\u9fff])(?=.*[A-Za-z]).{12,}$")).Count
    $htmlTags = ([regex]::Matches($text, "<[A-Za-z/][^>]*>")).Count
    $wordBulletPattern = [regex]::Escape(([char]0xF0B7).ToString())
    $circledPattern = "[{0}-{1}{2}-{3}{4}-{5}]" -f ([char]0x2776), ([char]0x277F), ([char]0x24EB), ([char]0x24F4), ([char]0x2460), ([char]0x2473)
    $wordBullets = ([regex]::Matches($text, $wordBulletPattern)).Count
    $circledMarkers = ([regex]::Matches($text, $circledPattern)).Count
    $score = ($headings * 6) + ($markdownBullets * 2) + ($orderedItems * 2) + $englishLines - ($htmlTags * 8) - ($wordBullets * 8) - ($circledMarkers * 3)

    [PSCustomObject]@{
        name = $Name
        status = $Status
        score = $score
        elapsedMs = [math]::Round($ElapsedMs, 2)
        bytes = (Get-Item -LiteralPath $OutputPath).Length
        lines = $lineCount
        headings = $headings
        markdownBullets = $markdownBullets
        orderedItems = $orderedItems
        englishLines = $englishLines
        htmlTags = $htmlTags
        wordBullets = $wordBullets
        circledMarkers = $circledMarkers
        output = $OutputPath
        note = $Note
    }
}

function New-RunnerProject {
    param(
        [PSCustomObject]$Candidate,
        [string]$ProjectDir
    )

    $srcDir = Join-Path $ProjectDir "src"
    New-Item -ItemType Directory -Force -Path $srcDir | Out-Null
    Set-Content -Encoding utf8 -LiteralPath (Join-Path $ProjectDir "Cargo.toml") -Value (New-CargoToml -Candidate $Candidate)
    Set-Content -Encoding utf8 -LiteralPath (Join-Path $srcDir "main.rs") -Value $Candidate.MainRs
}

function Invoke-RustCandidate {
    param([PSCustomObject]$Candidate)

    $safeName = $Candidate.Name -replace "[^A-Za-z0-9_.-]", "_"
    $projectDir = Join-Path $runnerRoot $safeName
    $outputPath = Join-Path $OutDir "$safeName.md"
    $logPath = Join-Path $OutDir "$safeName.log"

    New-RunnerProject -Candidate $Candidate -ProjectDir $projectDir

    $timer = [Diagnostics.Stopwatch]::StartNew()
    $status = "ok"
    $note = $Candidate.Note
    $oldTargetDir = $env:CARGO_TARGET_DIR
    $env:CARGO_TARGET_DIR = Join-Path $runnerRoot "target"

    try {
        & cargo run --quiet --manifest-path (Join-Path $projectDir "Cargo.toml") -- $docxPath $outputPath *> $logPath
        if ($LASTEXITCODE -ne 0) {
            $status = "failed"
            $note = "cargo run exit code $LASTEXITCODE; see log: $logPath"
        } elseif (-not (Test-Path -LiteralPath $outputPath)) {
            $status = "failed"
            $note = "converter did not produce output; see log: $logPath"
        }
    } catch {
        $status = "failed"
        $note = "$($_.Exception.Message); see log: $logPath"
        $note | Set-Content -Encoding utf8 -LiteralPath $logPath
    } finally {
        $timer.Stop()
        $env:CARGO_TARGET_DIR = $oldTargetDir
    }

    $results.Add((Get-MarkdownMetrics -Name $Candidate.Name -OutputPath $outputPath -ElapsedMs $timer.Elapsed.TotalMilliseconds -Status $status -Note $note))
}

Write-Host "DOCX: $docxPath"
Write-Host "OUT : $OutDir"
Write-Host "Only Rust crates are tested. No Python, Node, Pandoc, or LibreOffice."
Write-Host ""

foreach ($candidate in $candidates) {
    Write-Host "Running $($candidate.Name)..."
    Invoke-RustCandidate -Candidate $candidate
}

$sorted = $results | Sort-Object -Property @{ Expression = "status"; Descending = $false }, @{ Expression = "score"; Descending = $true }
$summaryCsv = Join-Path $OutDir "summary.csv"
$summaryMd = Join-Path $OutDir "summary.md"
$sorted | Export-Csv -NoTypeInformation -Encoding utf8 -LiteralPath $summaryCsv

$markdownRows = $sorted | ForEach-Object {
    $escapedNote = $_.note -replace "\|", "/"
    "| $($_.name) | $($_.status) | $($_.score) | $($_.headings) | $($_.markdownBullets) | $($_.orderedItems) | $($_.englishLines) | $($_.htmlTags) | $($_.wordBullets) | $($_.circledMarkers) | $($_.elapsedMs) | $escapedNote |"
}

$summaryLines = @(
    "# Rust DOCX to Markdown Comparison",
    "",
    "- Source: ``$docxPath``",
    "- Output: ``$OutDir``",
    "- Candidates: dm2xcod, anytomd, markdownify, office_oxide, rdocx",
    "",
    "| Converter | Status | Score | Headings | Bullets | Ordered | English lines | HTML tags | Word bullets | Circled markers | ms | Note |",
    "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|"
) + $markdownRows + @(
    "",
    "Score is only a rough residue heuristic for this project: more markdown headings/lists and English lines is good; leftover HTML tags, Word bullets, and circled number markers are bad.",
    "Open each generated `.md` file and compare by eye before choosing the library."
)

$summaryLines | Set-Content -Encoding utf8 -LiteralPath $summaryMd

$sorted | Format-Table name, status, score, headings, markdownBullets, orderedItems, englishLines, htmlTags, wordBullets, circledMarkers, elapsedMs, note -AutoSize
Write-Host ""
Write-Host "Summary: $summaryMd"
Write-Host "CSV    : $summaryCsv"

if (-not $KeepRunner) {
    Remove-Item -LiteralPath $runnerRoot -Recurse -Force
}
