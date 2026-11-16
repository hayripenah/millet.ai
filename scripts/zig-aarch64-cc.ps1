$final = New-Object System.Collections.Generic.List[string]
for ($i = 0; $i -lt $args.Count; $i++) {
    $a = [string]$args[$i]
    if ($a -eq '--target') { $i++; continue }
    if ($a.StartsWith('--target=')) { continue }
    if ($a -eq '--fix-cortex-a53-843419') { continue }
    if ($a -eq '-Wl,--fix-cortex-a53-843419') { continue }
    [void]$final.Add($a)
}
$zig = Get-Command zig -ErrorAction Stop
& $zig.Source cc -target aarch64-linux-gnu @final
exit $LASTEXITCODE
