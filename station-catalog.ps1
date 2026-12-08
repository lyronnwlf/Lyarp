param([string]$Source, [string]$Output)
$ErrorActionPreference = 'Stop'
$rust = Get-Content -LiteralPath (Join-Path $Source 'crates\larp-game\src\settings.rs') -Raw
$list = $rust.Substring($rust.IndexOf('pub const SETTINGS:'))
function Choices($text) {
    if ($text -eq 'QUALITY') { return 'low|medium|high|ultra' }
    if ($text -eq 'SWITCH') { return 'off|on' }
    return (([regex]::Matches($text, '\bc\("([^"]+)"') | ForEach-Object { $_.Groups[1].Value }) -join '|')
}
$rows = @(
    foreach ($m in [regex]::Matches($list, '(?ms)^    Setting \{\s*\r?\n(.*?)^    \},')) {
        $body = $m.Groups[1].Value
        $key = [regex]::Match($body, 'key: "([^"]+)"').Groups[1].Value
        if (!$key -or $key -match '^(reflex|nvapi_cvv|language|first_person)$') { continue }
        $label = [regex]::Match($body, 'label: "([^"]+)"').Groups[1].Value
        $when = [regex]::Match($body, 'when: When::(\w+)').Groups[1].Value
        $choices = Choices ([regex]::Match($body, '(?s)choices:\s*(.*?),\s*when:').Groups[1].Value)
        $choices = (($choices -split '\|' | Where-Object { $_ -notin 'dlss','240' }) -join '|')
        if ($choices) { "$key`t$label`t$when`t$choices" }
    }
    foreach ($m in [regex]::Matches($list, '(?m)^    untested\("([^"]+)", "([^"]+)", "[^"]*", 0x[\da-f]+, Kind::\w+, (.+), When::(\w+)\),')) {
        $choices = Choices $m.Groups[3].Value
        if ($choices) { "$($m.Groups[1].Value)`t$($m.Groups[2].Value)`t$($m.Groups[4].Value)*`t$choices" }
    }
)
if ($rows.Count -lt 55 -or $rows.Count -ne @($rows | ForEach-Object { ($_ -split "`t")[0] } | Sort-Object -Unique).Count) {
    throw "Unexpected launcher setting schema ($($rows.Count) rows)"
}
[IO.File]::WriteAllLines($Output, [string[]]$rows, [Text.UTF8Encoding]::new($false))
"Embedded $($rows.Count) engine settings."
