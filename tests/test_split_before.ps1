# Regression: `-b` (before) must place the new/joined pane BEFORE the target —
# left for -h, above for -v — for split-window and join-pane. Before this fix
# the flag was dropped end to end (client getopt reconstruction, the IPC request,
# and the tree helper all assumed "after"), so a left/top sidebar was impossible.
#
# Also guards the two placement-dependent side effects: the -l size must apply to
# the correct (new) pane, and a non-detached split must focus the new pane.
#
# Run: pwsh -NoProfile -ExecutionPolicy Bypass -File tests\test_split_before.ps1

$ErrorActionPreference = "Stop"
. "$PSScriptRoot\psmux_test_helpers.ps1"

$ctx = New-PsmuxTestEnv -Tag 'before'
$PSMUX = $ctx.PsmuxExe
$ns = Register-PsmuxNamespace -Ctx $ctx -Namespace "before"
$pass = 0; $fail = 0
function Write-Result($name, $ok, $msg) {
    if ($ok) { Write-Host "  [PASS] $name" -ForegroundColor Green; $script:pass++ }
    else     { Write-Host "  [FAIL] $name : $msg" -ForegroundColor Red; $script:fail++ }
}

# Run a psmux command in our namespace.
function P { & $PSMUX -L $ns @args }

Write-Host ""
Write-Host "=== split-window / join-pane -b (before) placement ===" -ForegroundColor Cyan
Write-Host "  psmux: $PSMUX" -ForegroundColor DarkGray

try {
    # ── split-window -h -b: new pane on the LEFT, sized by -l ──────────────
    P new-session -d -s s1 -x 172 -y 52 2>&1 | Out-Null
    Start-Sleep -Milliseconds 800
    $nid = (P split-window -t s1 -d -h -b -l 20 -P -F '#{pane_id}').Trim()
    Start-Sleep -Milliseconds 400
    # left of the NEW pane must be 0 (it is leftmost).
    $newLeft = (P list-panes -t s1 -F '#{pane_id} #{pane_left}' |
        Where-Object { $_ -match "^$([regex]::Escape($nid)) " }) -replace '.*\s',''
    Write-Result "split -h -b: new pane is leftmost (left=0)" ($newLeft -eq '0') "left=$newLeft"
    # the new (left) pane carries the -l 20 size (narrow, well under half of 172).
    $newWidth = [int]((P list-panes -t s1 -F '#{pane_id} #{pane_width}' |
        Where-Object { $_ -match "^$([regex]::Escape($nid)) " }) -replace '.*\s','')
    Write-Result "split -h -b: -l 20 sized the NEW pane (~20 cols)" ($newWidth -ge 15 -and $newWidth -le 25) "width=$newWidth"

    # ── regression: split-window -h (no -b): new pane on the RIGHT ─────────
    P new-session -d -s s2 -x 172 -y 52 2>&1 | Out-Null
    Start-Sleep -Milliseconds 800
    $nid2 = (P split-window -t s2 -d -h -l 20 -P -F '#{pane_id}').Trim()
    Start-Sleep -Milliseconds 400
    $newLeft2 = (P list-panes -t s2 -F '#{pane_id} #{pane_left}' |
        Where-Object { $_ -match "^$([regex]::Escape($nid2)) " }) -replace '.*\s',''
    Write-Result "split -h (no -b): new pane is NOT leftmost (unchanged)" ($newLeft2 -ne '0') "left=$newLeft2"

    # ── split-window -v -b: new pane on TOP ───────────────────────────────
    P new-session -d -s s3 -x 172 -y 52 2>&1 | Out-Null
    Start-Sleep -Milliseconds 800
    $nid3 = (P split-window -t s3 -d -v -b -l 10 -P -F '#{pane_id}').Trim()
    Start-Sleep -Milliseconds 400
    $newTop = (P list-panes -t s3 -F '#{pane_id} #{pane_top}' |
        Where-Object { $_ -match "^$([regex]::Escape($nid3)) " }) -replace '.*\s',''
    Write-Result "split -v -b: new pane is topmost (top=0)" ($newTop -eq '0') "top=$newTop"

    # ── non-detached split -h -b: focus lands on the new (left) pane ───────
    P new-session -d -s s4 -x 172 -y 52 2>&1 | Out-Null
    Start-Sleep -Milliseconds 800
    P split-window -t s4 -h -b 2>&1 | Out-Null
    Start-Sleep -Milliseconds 400
    $act = (P display-message -t s4 -p '#{pane_left}:#{pane_active}').Trim()
    Write-Result "split -h -b (attached): active pane is the new leftmost one" ($act -eq '0:1') "left:active=$act"

    # ── join-pane -h -b: joined pane on the LEFT of the target ─────────────
    P new-session -d -s j -x 172 -y 52 2>&1 | Out-Null
    Start-Sleep -Milliseconds 800
    P new-window -t j 2>&1 | Out-Null
    Start-Sleep -Milliseconds 600
    # Two windows now exist; grab their display indices.
    $wins = @(P list-panes -t j -s -F '#{window_index}' | ForEach-Object { $_.Trim() } | Sort-Object -Unique)
    $srcWin = $wins[1]; $tgtWin = $wins[0]
    $joinId = (P list-panes -t "j:$srcWin" -F '#{pane_id}').Trim()
    P join-pane -h -b -s "j:$srcWin" -t "j:$tgtWin" 2>&1 | Out-Null
    Start-Sleep -Milliseconds 600
    $joinLeft = (P list-panes -t "j:$tgtWin" -F '#{pane_id} #{pane_left}' |
        Where-Object { $_ -match "^$([regex]::Escape($joinId)) " }) -replace '.*\s',''
    Write-Result "join-pane -h -b: joined pane is leftmost (left=0)" ($joinLeft -eq '0') "left=$joinLeft"
}
finally {
    Remove-PsmuxTestEnv -Ctx $ctx
}

Write-Host ""
Write-Host "=== Results: $pass passed, $fail failed ===" -ForegroundColor Cyan
if ($fail -gt 0) { exit 1 } else { exit 0 }
