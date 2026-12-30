# Run from the repository root. Read the actual Git index, including staged
# content, without printing a matched secret or a private path in CI logs.
[CmdletBinding()]
param(
    [string]$Binary,
    [switch]$CheckCommit,
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$blocked = '(?i)(^|/)(\.env(?:\..*)?|\.codex|\.claude|\.cursor|\.idea|\.vscode|node_modules|target|build|dist|releases|logs?|sessions?|__pycache__|AGENTS\.md|CLAUDE\.md|auth\.json|credentials(?:\..*)?|id_(?:rsa|ed25519)|secrets?)(/|$)|\.(?:csv|ini|log(?:\.\d+)?|jsonl|ndjson|pem|pfx|p12|key|sqlite3?|db|bak|dmp|tmp|zip|7z|gz|exe|dll|pdb|d)$'
$patterns = [ordered]@{
    'local path' = '(?i)(?:[a-z]:[\\/]+(?:Users|Documents and Settings)[\\/]+|/(?:home|Users)/)[^\\/\s"<>]+'
    'email' = '(?i)[a-z0-9._%+-]+@(?!users\.noreply\.github\.com\b)[a-z0-9.-]+\.[a-z]{2,}\b'
    'private key' = '-----BEGIN (?:[A-Z ]+ )?PRIVATE KEY-----'
    'access token' = '(?i)(?:gh[pousr]_|github_pat_|sk-(?:proj-|svcacct-)?|xox[baprs]-|AKIA|ASIA|AIza)[a-z0-9_-]{16,}|\beyJ[\w-]{10,}\.[\w-]{8,}\.[\w-]{8,}'
    'credential' = '(?i)(?:password|passwd|api[_-]?key|secret[_-]?key|access[_-]?token|refresh[_-]?token|authorization|cookie|secret|token)["'']?\s*[:=]\s*["'']?[a-z0-9/+=._-]{8,}|\b(?:basic|bearer) [a-z0-9/+=._-]{12,}|https?://[^/:@\s]+:[^/@\s]+@'
    'conversation' = '(?i)(?:chatgpt\.com/(?:c|share)/|\.codex[\\/]+sessions[\\/]|"role"\s*:\s*"(?:user|assistant|system)"|rollout-\d{4}-\d\d-\d\d)'
}
function Find-PrivateText([string]$Text) {
    foreach ($entry in $patterns.GetEnumerator()) {
        if ($Text -cmatch $entry.Value) { return $entry.Key }
    }
}
function Test-Content([byte[]]$Bytes, [string]$Label) {
    $hit = Find-PrivateText ([Text.Encoding]::UTF8.GetString($Bytes))
    if ([Array]::IndexOf($Bytes, [byte]0) -ge 0) {
        foreach ($offset in 0,1) {
            if ($hit) { break }
            $hit = Find-PrivateText ([Text.Encoding]::Unicode.GetString($Bytes, $offset, $Bytes.Length-$offset))
        }
    }
    if ($hit) { throw "Privacy check failed in $Label ($hit). Inspect locally." }
}
function Read-GitBytes([string]$Arguments) {
    $p = [Diagnostics.Process]::new()
    $p.StartInfo.FileName = 'git'
    $p.StartInfo.Arguments = $Arguments
    $p.StartInfo.WorkingDirectory = (Get-Location).Path
    $p.StartInfo.UseShellExecute = $false
    $p.StartInfo.RedirectStandardOutput = $true
    $p.StartInfo.CreateNoWindow = $true
    $buf = [IO.MemoryStream]::new()
    try {
        [void]$p.Start()
        $p.StandardOutput.BaseStream.CopyTo($buf)
        $p.WaitForExit()
        if ($p.ExitCode -ne 0) { throw 'Git read failed.' }
        return ,$buf.ToArray()
    } finally { $p.Dispose(); $buf.Dispose() }
}
if ($SelfTest) {
    foreach ($name in 'logs/old.csv','src/.env.local','AGENTS.md','state/auth.json','cache/db.sqlite','bin/test.exe') {
        if ($name -notmatch $blocked) { throw 'Blocked name test failed.' }
    }
    foreach ($sample in @(('C:\'+'Users\sample\file'), ('user'+'@example.invalid'), ('ghp_'+('x'*24)), ('password'+'=dummyvalue'), ('chatgpt.com/'+'share/test'))) {
        if (-not (Find-PrivateText $sample)) { throw 'Text test failed.' }
    }
    $sample = [Text.Encoding]::Unicode.GetBytes('password'+'=dummyvalue')
    $caught = $false
    try { Test-Content $sample 'fixture' } catch { $caught = $_.Exception.Message -like '*credential*' }
    if (-not $caught) { throw 'Binary test failed.' }
    if (Find-PrivateText '123+user@users.noreply.github.com') { throw 'Noreply test failed.' }
    'Privacy rule self-test passed.'
    return
}
$index = [Text.Encoding]::UTF8.GetString((Read-GitBytes 'ls-files --stage -z'))
$count = 0
foreach ($item in $index.Split([char]0)) {
    if (-not $item) { continue }
    $count++
    if ($item -cnotmatch '^100(?:644|755) ([0-9a-f]{40,64}) 0\t([^\r\n]+)$') { throw 'Unexpected index entry.' }
    $oid = $Matches[1]
    $file = $Matches[2]
    if ($file -match $blocked -or (Find-PrivateText $file)) { throw "Blocked file at index entry $count." }
    Test-Content (Read-GitBytes "cat-file blob $oid") "index entry $count"
}
if ($count -eq 0) { throw 'No tracked files found.' }
if ($CheckCommit) {
    $commit = [Text.Encoding]::UTF8.GetString((Read-GitBytes 'cat-file commit HEAD'))
    $hit = Find-PrivateText $commit
    if ($hit) { throw "Privacy check failed in commit metadata ($hit)." }
}
if ($Binary) {
    $exe = Get-Item -LiteralPath $Binary
    if ($exe.Length -lt 2) { throw 'Empty release binary.' }
    Test-Content ([IO.File]::ReadAllBytes($exe.FullName)) 'release executable'
}
"Privacy checks passed for $count tracked files."
