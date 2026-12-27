param(
    [string]$ReposRoot = 'C:\Users\mark_\Code\repos',
    [string]$GitRef = 'origin/main',
    [ValidateSet('baseline', 'claims', 'steps', 'literal-steps', 'patches', 'single-consumers')]
    [string]$Mode = 'baseline',
    [ValidateSet('optimal', 'proposed')]
    [string]$Order = 'optimal',
    [ValidateSet('leave', 'inker', 'murm')]
    [string]$ErrandTarget = 'inker',
    [ValidateSet('merge', 'cut-e2d', 'cut-d2e')]
    [string]$EideticDramatis = 'merge'
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Strip-TomlComment([string]$Line) {
    $inS = $false; $inD = $false; $esc = $false
    for ($i = 0; $i -lt $Line.Length; $i++) {
        $c = $Line[$i]
        if ($esc) { $esc = $false; continue }
        if ($inD -and $c -eq '\') { $esc = $true; continue }
        if (-not $inS -and $c -eq '"') { $inD = -not $inD; continue }
        if (-not $inD -and $c -eq "'") { $inS = -not $inS; continue }
        if (-not $inS -and -not $inD -and $c -eq '#') { return $Line.Substring(0, $i) }
    }
    return $Line
}

function Join-TomlStatements([string]$Text) {
    $stmts = New-Object System.Collections.Generic.List[string]
    $buf = ''
    $depth = 0; $inS = $false; $inD = $false; $esc = $false; $inMLD = $false; $inMLS = $false
    foreach ($raw in ($Text -split "`r?`n")) {
        $line = if ($inMLD -or $inMLS) { $raw } else { Strip-TomlComment $raw }
        if (-not $buf -and $line.Trim() -eq '') { continue }
        $trimmed = $line.Trim()
        $isHeader = (-not $buf -and $depth -eq 0 -and $trimmed -match '^\[.*\]$')
        if (-not $isHeader) {
            for ($i = 0; $i -lt $line.Length; $i++) {
                if (-not $inS -and -not $inMLS -and $i + 2 -lt $line.Length -and $line.Substring($i, 3) -eq '"""') {
                    $inMLD = -not $inMLD; $i += 2; continue
                }
                if (-not $inD -and -not $inMLD -and $i + 2 -lt $line.Length -and $line.Substring($i, 3) -eq "'''") {
                    $inMLS = -not $inMLS; $i += 2; continue
                }
                if ($inMLD -or $inMLS) { continue }
                $c = $line[$i]
                if ($esc) { $esc = $false; continue }
                if ($inD -and $c -eq '\') { $esc = $true; continue }
                if (-not $inS -and $c -eq '"') { $inD = -not $inD; continue }
                if (-not $inD -and $c -eq "'") { $inS = -not $inS; continue }
                if (-not $inS -and -not $inD) {
                    if ($c -eq '[' -or $c -eq '{') { $depth++ }
                    elseif (($c -eq ']' -or $c -eq '}') -and $depth -gt 0) { $depth-- }
                }
            }
        }
        $buf = if ($buf) { "$buf $trimmed" } else { $trimmed }
        if ($depth -eq 0 -and -not $inMLD -and -not $inMLS -and -not $inD -and -not $inS) {
            if ($buf.Trim() -ne '') { $stmts.Add($buf.Trim()) }
            $buf = ''
        }
    }
    if ($buf.Trim() -ne '') { $stmts.Add($buf.Trim()) }
    return $stmts
}

function Parse-InlineFields([string]$Rhs) {
    $res = @{ package = $null; git = $null; path = $null; workspace = $false; optional = $false }
    if ($Rhs -match '^\s*"[^"]*"\s*$') { return $res }
    if ($Rhs -match '(?:^|[,{\s])package\s*=\s*"([^"]+)"') { $res.package = $Matches[1] }
    if ($Rhs -match '(?:^|[,{\s])git\s*=\s*"([^"]+)"') { $res.git = $Matches[1] }
    if ($Rhs -match '(?:^|[,{\s])path\s*=\s*"([^"]+)"') { $res.path = $Matches[1] }
    if ($Rhs -match '(?:^|[,{\s])workspace\s*=\s*true\b') { $res.workspace = $true }
    if ($Rhs -match '(?:^|[,{\s])optional\s*=\s*true\b') { $res.optional = $true }
    return $res
}

function Normalize-RelPath([string]$BaseDir, [string]$Rel) {
    $combined = if ($BaseDir) { "$BaseDir/$Rel" } else { $Rel }
    $parts = New-Object System.Collections.Generic.List[string]
    foreach ($seg in ($combined -replace '\\', '/' -split '/')) {
        if ($seg -eq '' -or $seg -eq '.') { continue }
        if ($seg -eq '..') {
            if ($parts.Count -gt 0) { $parts.RemoveAt($parts.Count - 1) }
        } else { $parts.Add($seg) }
    }
    return ($parts -join '/')
}

function Classify-DepSection([string]$Sec) {
    $s = $Sec.Trim()
    if ($s -match '^patch(\.|$)') { return @{ role = 'patch'; sub = $s.Substring(5).TrimStart('.') } }
    if ($s -eq 'workspace.dependencies') { return @{ role = 'wsdep'; sub = $null } }
    if ($s -match '^workspace\.dependencies\.(.+)$') { return @{ role = 'wsdep_sub'; sub = ($Matches[1].Trim('"', "'")) } }
    $t = $s
    if ($t -match '^target\.(.+)$') {
        $rest = $Matches[1]
        if ($rest -match "^'[^']+'\.(.+)$") { $t = $Matches[1] }
        elseif ($rest -match '^"[^"]+"\.(.+)$') { $t = $Matches[1] }
        elseif ($rest -match '^[^.]+\.(.+)$') { $t = $Matches[1] }
    }
    foreach ($k in @('dependencies', 'dev-dependencies', 'build-dependencies')) {
        if ($t -eq $k) { return @{ role = $k; sub = $null } }
        if ($t.StartsWith("$k.")) {
            $alias = $t.Substring($k.Length + 1).Trim('"', "'")
            if ($alias -notmatch '\.') { return @{ role = "$k`_sub"; sub = $alias } }
        }
    }
    return @{ role = 'other'; sub = $null }
}

function Apply-DepField([object]$Obj, [string]$Field, [string]$Rhs, [string]$Dir) {
    if ($Field -eq 'package' -and $Rhs -match '^"([^"]+)"') { $Obj.package = $Matches[1] }
    elseif ($Field -eq 'git' -and $Rhs -match '^"([^"]+)"') { $Obj.git = $Matches[1] }
    elseif ($Field -eq 'path' -and $Rhs -match '^"([^"]+)"') { $Obj.path = Normalize-RelPath $Dir $Matches[1] }
    elseif ($Field -eq 'workspace' -and $Rhs -eq 'true') { $Obj.workspace = $true }
    elseif ($Field -eq 'optional' -and $Rhs -eq 'true') { $Obj.optional = $true }
}

function Parse-CargoToml([string]$Repo, [string]$RelPath, [string]$Content) {
    $dir = if ($RelPath -match '^(.+)/Cargo\.toml$') { $Matches[1] } else { '' }
    $pkgName = $null; $isWorkspace = $false
    $wsDeps = @{}; $depMap = @{}; $secIdx = 0
    $deps = New-Object System.Collections.Generic.List[object]
    $patches = New-Object System.Collections.Generic.List[string]
    $sec = ''; $secInfo = @{ role = 'other'; sub = $null }

    foreach ($st in (Join-TomlStatements $Content)) {
        if ($st -match '^\[\[(.+)\]\]$') { $sec = ''; $secInfo = @{ role = 'other'; sub = $null }; continue }
        if ($st -match '^\[(.+)\]$') {
            $sec = $Matches[1].Trim(); $secIdx++
            if ($sec -eq 'workspace' -or $sec.StartsWith('workspace.')) { $isWorkspace = $true }
            $secInfo = Classify-DepSection $sec
            continue
        }
        $eq = $st.IndexOf('=')
        if ($eq -le 0) { continue }
        $rawKey = $st.Substring(0, $eq).Trim()
        $rhs = $st.Substring($eq + 1).Trim()
        $dotAlias = $null; $dotField = $null
        if ($rawKey -match '^([A-Za-z0-9_-]+)\.([A-Za-z0-9_-]+)$') {
            $dotAlias = $Matches[1]; $dotField = $Matches[2]
        }
        $key = $rawKey.Trim('"', "'")

        if ($sec -eq 'package' -and $key -eq 'name' -and $rhs -match '^"([^"]+)"') {
            $pkgName = $Matches[1]; continue
        }
        if ($secInfo.role -eq 'patch') {
            if ($rhs -match 'github\.com/merely-made/([A-Za-z0-9_.-]+?)(?:\.git)?["'']') {
                $patches.Add("$key -> $($Matches[1])")
            } elseif ($secInfo.sub -match 'github\.com/merely-made/([A-Za-z0-9_.-]+?)(?:\.git)?["'']?') {
                $patches.Add("$($Matches[1])::$key")
            }
            continue
        }
        if ($secInfo.role -eq 'wsdep') {
            if ($dotAlias) {
                if (-not $wsDeps.ContainsKey($dotAlias)) { $wsDeps[$dotAlias] = @{ package = $dotAlias; git = $null; path = $null } }
                if ($dotField -eq 'package' -and $rhs -match '^"([^"]+)"') { $wsDeps[$dotAlias].package = $Matches[1] }
                elseif ($dotField -eq 'git' -and $rhs -match '^"([^"]+)"') { $wsDeps[$dotAlias].git = $Matches[1] }
                elseif ($dotField -eq 'path' -and $rhs -match '^"([^"]+)"') { $wsDeps[$dotAlias].path = Normalize-RelPath $dir $Matches[1] }
            } else {
                $f = Parse-InlineFields $rhs
                $wsDeps[$key] = @{
                    package = if ($f.package) { $f.package } else { $key }
                    git = $f.git
                    path = if ($f.path) { Normalize-RelPath $dir $f.path } else { $null }
                }
            }
            continue
        }
        if ($secInfo.role -eq 'wsdep_sub') {
            $a = $secInfo.sub
            if (-not $wsDeps.ContainsKey($a)) { $wsDeps[$a] = @{ package = $a; git = $null; path = $null } }
            if ($key -eq 'package' -and $rhs -match '^"([^"]+)"') { $wsDeps[$a].package = $Matches[1] }
            elseif ($key -eq 'git' -and $rhs -match '^"([^"]+)"') { $wsDeps[$a].git = $Matches[1] }
            elseif ($key -eq 'path' -and $rhs -match '^"([^"]+)"') { $wsDeps[$a].path = Normalize-RelPath $dir $Matches[1] }
            continue
        }
        if ($secInfo.role -in @('dependencies', 'dev-dependencies', 'build-dependencies')) {
            if ($dotAlias) {
                $mk = "${secIdx}::$($secInfo.role)::${dotAlias}"
                if (-not $depMap.ContainsKey($mk)) {
                    $obj = [PSCustomObject]@{ alias = $dotAlias; table = $secInfo.role; package = $null; git = $null; path = $null; workspace = $false; optional = $false }
                    $depMap[$mk] = $obj; $deps.Add($obj)
                }
                Apply-DepField $depMap[$mk] $dotField $rhs $dir
            } else {
                $f = Parse-InlineFields $rhs
                $obj = [PSCustomObject]@{
                    alias = $key; table = $secInfo.role; package = $f.package; git = $f.git
                    path = if ($f.path) { Normalize-RelPath $dir $f.path } else { $null }
                    workspace = $f.workspace; optional = $f.optional
                }
                $depMap["${secIdx}::$($secInfo.role)::${key}"] = $obj
                $deps.Add($obj)
            }
            continue
        }
        if ($secInfo.role -in @('dependencies_sub', 'dev-dependencies_sub', 'build-dependencies_sub')) {
            $baseRole = $secInfo.role -replace '_sub$', ''
            $a = $secInfo.sub
            $mk = "${secIdx}::${baseRole}::${a}"
            if (-not $depMap.ContainsKey($mk)) {
                $obj = [PSCustomObject]@{ alias = $a; table = $baseRole; package = $null; git = $null; path = $null; workspace = $false; optional = $false }
                $depMap[$mk] = $obj; $deps.Add($obj)
            }
            Apply-DepField $depMap[$mk] $key $rhs $dir
        }
    }
    return [PSCustomObject]@{
        Repo = $Repo; RelPath = $RelPath; Dir = $dir; Package = $pkgName
        IsWorkspace = $isWorkspace; WsDeps = $wsDeps; RawDeps = $deps; Patches = $patches
    }
}

function Is-VendoredPath([string]$RelPath) {
    return ($RelPath -match '(^|/)vendor/|(^|/)patches/|^support/patches/|^support/name-claims/')
}

function Read-RepoManifestsFromGit([string]$RepoPath, [string]$Ref) {
    $out = @{}
    $lines = @(git -C $RepoPath ls-tree -r $Ref | Where-Object { $_ -match '\t(.*/)?Cargo\.toml$' })
    if ($lines.Count -eq 0) { return $out }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = 'git'
    $psi.Arguments = "-C `"$RepoPath`" cat-file --batch"
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    $order = New-Object System.Collections.Generic.List[string]
    foreach ($l in $lines) {
        if ($l -match '^\d+\s+blob\s+([0-9a-f]+)\t(.+)$') {
            $sha = $Matches[1]; $rel = $Matches[2]
            $order.Add($rel)
            $proc.StandardInput.WriteLine($sha)
        }
    }
    $proc.StandardInput.Close()
    $ms = New-Object System.IO.MemoryStream
    $proc.StandardOutput.BaseStream.CopyTo($ms)
    $proc.WaitForExit()
    $bytes = $ms.ToArray(); $pos = 0; $enc = [System.Text.Encoding]::UTF8
    foreach ($rel in $order) {
        $nl = [Array]::IndexOf($bytes, [byte]10, $pos)
        $hdr = $enc.GetString($bytes, $pos, $nl - $pos).Trim()
        $size = [int](($hdr -split ' ')[2])
        $pos = $nl + 1
        $out[$rel] = $enc.GetString($bytes, $pos, $size)
        $pos += $size + 1
    }
    return $out
}

$manifests = @{}; $wsByRepo = @{}; $pkgIndex = @{}
$repoDirs = Get-ChildItem -Directory $ReposRoot | Where-Object {
    (Test-Path (Join-Path $_.FullName '.git')) -and ($_.Name -notmatch '^\.')
} | Sort-Object Name

foreach ($rd in $repoDirs) {
    $rn = $rd.Name; $rp = $rd.FullName; $ref = $GitRef
    git -C $rp rev-parse --verify --quiet $ref 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { $ref = 'HEAD' }
    $blobs = Read-RepoManifestsFromGit $rp $ref
    if ($blobs.Count -eq 0) { continue }
    $wsByRepo[$rn] = New-Object System.Collections.Generic.List[object]
    foreach ($p in ($blobs.Keys | Sort-Object)) {
        $m = Parse-CargoToml $rn $p $blobs[$p]
        $id = "${rn}::${p}"
        $manifests[$id] = $m
        if ($m.IsWorkspace) { $wsByRepo[$rn].Add($m) }
        if ($m.Package -and $m.Package -ne 'tests' -and -not (Is-VendoredPath $p)) {
            if (-not $pkgIndex.ContainsKey($m.Package)) { $pkgIndex[$m.Package] = $id }
        }
    }
}

function Find-EnclosingWorkspace([object]$Manifest) {
    $cands = $wsByRepo[$Manifest.Repo] | Where-Object {
        $_.Dir -eq '' -or $Manifest.Dir -eq $_.Dir -or $Manifest.Dir.StartsWith("$($_.Dir)/")
    } | Sort-Object { $_.Dir.Length } -Descending
    foreach ($c in $cands) { if ($c.WsDeps.Count -gt 0) { return $c } }
    if ($cands) { return ($cands | Select-Object -First 1) }
    return $null
}

$crateEdges = New-Object System.Collections.Generic.List[object]
foreach ($id in ($manifests.Keys | Sort-Object)) {
    $m = $manifests[$id]
    if (-not $m.Package -or (Is-VendoredPath $m.RelPath)) { continue }
    $ws = Find-EnclosingWorkspace $m
    foreach ($d in $m.RawDeps) {
        $pkg = if ($d.package) { $d.package } else { $d.alias }
        $git = $d.git; $path = $d.path
        if ($d.workspace -and $ws -and $ws.WsDeps.ContainsKey($d.alias)) {
            $wd = $ws.WsDeps[$d.alias]
            if (-not $d.package -and $wd.package) { $pkg = $wd.package }
            if (-not $git) { $git = $wd.git }
            if (-not $path) { $path = $wd.path }
        }
        $dstId = $null; $dstRepo = $null; $via = $null
        if ($path) {
            $cand = if ($path -eq '') { "$($m.Repo)::Cargo.toml" } else { "$($m.Repo)::${path}/Cargo.toml" }
            if ($manifests.ContainsKey($cand)) { $dstId = $cand; $dstRepo = $m.Repo; $via = 'path' }
        }
        if (-not $dstRepo -and $git -and $git -match 'github\.com/merely-made/([A-Za-z0-9_.-]+?)(?:\.git)?$') {
            $gRepo = $Matches[1]
            if ($gRepo -eq 'mer3ly-net') { $gRepo = 'mer3ly.net' }
            $dstRepo = $gRepo; $via = 'git'
            if ($pkgIndex.ContainsKey($pkg) -and $manifests[$pkgIndex[$pkg]].Repo -eq $gRepo) { $dstId = $pkgIndex[$pkg] }
        }
        if (-not $dstRepo -and -not $git -and -not $path -and $pkgIndex.ContainsKey($pkg)) {
            $candId = $pkgIndex[$pkg]
            $dstId = $candId; $dstRepo = $manifests[$candId].Repo; $via = 'registry-name'
        }
        if (-not $dstRepo) { continue }
        $kind = if ($d.table -eq 'dev-dependencies') { 'dev' } elseif ($d.optional) { 'optional' } else { 'normal' }
        $crateEdges.Add([PSCustomObject]@{
            SrcId = $id; SrcRepo = $m.Repo; SrcPkg = $m.Package; SrcPath = $m.RelPath
            DstId = $dstId; DstRepo = $dstRepo; DstPkg = $pkg; Kind = $kind; Via = $via
        })
    }
}

function Get-RepoGraph([hashtable]$CrateOwnerMap, [hashtable]$DroppedCrateEdges, [hashtable]$ExtraRepoEdges) {
    $edges = @{}
    foreach ($ce in $crateEdges) {
        if ($DroppedCrateEdges.ContainsKey("$($ce.SrcId)->$($ce.DstPkg)::$($ce.Kind)") -or
            $DroppedCrateEdges.ContainsKey("$($ce.SrcId)->$($ce.DstPkg)") -or
            $DroppedCrateEdges.ContainsKey("SRC::$($ce.SrcId)")) { continue }
        $sr = if ($CrateOwnerMap.ContainsKey($ce.SrcId)) { $CrateOwnerMap[$ce.SrcId] } else { $ce.SrcRepo }
        while ($CrateOwnerMap.ContainsKey("REPO::$sr")) { $sr = $CrateOwnerMap["REPO::$sr"] }
        $dr = if ($ce.DstId -and $CrateOwnerMap.ContainsKey($ce.DstId)) { $CrateOwnerMap[$ce.DstId] }
              elseif ($CrateOwnerMap.ContainsKey("PKG::$($ce.DstPkg)")) { $CrateOwnerMap["PKG::$($ce.DstPkg)"] }
              else { $ce.DstRepo }
        while ($CrateOwnerMap.ContainsKey("REPO::$dr")) { $dr = $CrateOwnerMap["REPO::$dr"] }
        if ($sr -eq $dr -or $sr -eq '__OUT__' -or $dr -eq '__OUT__') { continue }
        $rk = "${sr}->${dr}"
        if (-not $edges.ContainsKey($rk)) {
            $edges[$rk] = @{ Src = $sr; Dst = $dr; normal = [System.Collections.Generic.HashSet[string]]::new(); optional = [System.Collections.Generic.HashSet[string]]::new(); dev = [System.Collections.Generic.HashSet[string]]::new() }
        }
        [void]$edges[$rk][$ce.Kind].Add("$($ce.SrcPkg)->$($ce.DstPkg)")
    }
    foreach ($xk in $ExtraRepoEdges.Keys) {
        if (-not $edges.ContainsKey($xk)) {
            $p = $xk -split '->'
            $edges[$xk] = @{ Src = $p[0]; Dst = $p[1]; normal = [System.Collections.Generic.HashSet[string]]::new(); optional = [System.Collections.Generic.HashSet[string]]::new(); dev = [System.Collections.Generic.HashSet[string]]::new() }
        }
        [void]$edges[$xk]['normal'].Add($ExtraRepoEdges[$xk])
    }
    return $edges
}

function Get-Sccs([hashtable]$Edges, [string[]]$AllowedKinds) {
    $adj = @{}; $nodes = [System.Collections.Generic.HashSet[string]]::new()
    foreach ($e in $Edges.Values) {
        $has = $false
        foreach ($k in $AllowedKinds) { if ($e[$k].Count -gt 0) { $has = $true; break } }
        if (-not $has) { continue }
        [void]$nodes.Add($e.Src); [void]$nodes.Add($e.Dst)
        if (-not $adj.ContainsKey($e.Src)) { $adj[$e.Src] = [System.Collections.Generic.List[string]]::new() }
        $adj[$e.Src].Add($e.Dst)
    }
    $idxMap = @{}; $lowMap = @{}; $onStack = @{}
    $stack = [System.Collections.Generic.Stack[string]]::new()
    $sccs = [System.Collections.Generic.List[object]]::new()
    $script:tIdx = 0
    function StrongConnect([string]$v) {
        $idxMap[$v] = $script:tIdx; $lowMap[$v] = $script:tIdx; $script:tIdx++
        $stack.Push($v); $onStack[$v] = $true
        if ($adj.ContainsKey($v)) {
            foreach ($w in ($adj[$v] | Sort-Object -Unique)) {
                if (-not $idxMap.ContainsKey($w)) {
                    StrongConnect $w
                    if ($lowMap[$w] -lt $lowMap[$v]) { $lowMap[$v] = $lowMap[$w] }
                } elseif ($onStack[$w] -and $idxMap[$w] -lt $lowMap[$v]) {
                    $lowMap[$v] = $idxMap[$w]
                }
            }
        }
        if ($lowMap[$v] -eq $idxMap[$v]) {
            $comp = [System.Collections.Generic.List[string]]::new()
            while ($true) {
                $w = $stack.Pop(); $onStack[$w] = $false; $comp.Add($w)
                if ($w -eq $v) { break }
            }
            if ($comp.Count -gt 1) { $sccs.Add(@($comp | Sort-Object)) }
        }
    }
    foreach ($n in ($nodes | Sort-Object)) { if (-not $idxMap.ContainsKey($n)) { StrongConnect $n } }
    return ,$sccs
}

function Print-GraphSummary([string]$Title, [hashtable]$Edges, [bool]$VerboseEdges = $true) {
    Write-Output "=== $Title ==="
    $nCount = 0; $oCount = 0; $dCount = 0
    foreach ($e in $Edges.Values) {
        if ($e.normal.Count -gt 0) { $nCount++ }
        elseif ($e.optional.Count -gt 0) { $oCount++ }
        elseif ($e.dev.Count -gt 0) { $dCount++ }
    }
    Write-Output ("Repo edges: total={0} (normal={1}, optional-only={2}, dev-only={3})" -f $Edges.Count, $nCount, $oCount, $dCount)
    foreach ($filterName in @('all (normal+optional+dev)', 'non-dev (normal+optional)', 'normal-only')) {
        $kinds = if ($filterName.StartsWith('all')) { @('normal','optional','dev') }
                 elseif ($filterName.StartsWith('non-dev')) { @('normal','optional') }
                 else { @('normal') }
        $sccs = Get-Sccs $Edges $kinds
        Write-Output ("  Loops [{0}]: {1} SCC(s)" -f $filterName, $sccs.Count)
        foreach ($comp in $sccs) {
            Write-Output ("    SCC ({0} repos): {1}" -f $comp.Count, ($comp -join ', '))
            if (-not $VerboseEdges) { continue }
            $set = [System.Collections.Generic.HashSet[string]]::new([string[]]$comp)
            foreach ($rk in ($Edges.Keys | Sort-Object)) {
                $e = $Edges[$rk]
                if (-not ($set.Contains($e.Src) -and $set.Contains($e.Dst))) { continue }
                $parts = @()
                foreach ($k in $kinds) {
                    if ($e[$k].Count -gt 0) { $parts += "${k}:[" + (($e[$k] | Sort-Object) -join ', ') + "]" }
                }
                if ($parts.Count -gt 0) { Write-Output ("      {0} -> {1} :: {2}" -f $e.Src, $e.Dst, ($parts -join '; ')) }
            }
        }
    }
}

function Apply-EideticDramatis([hashtable]$Owners, [hashtable]$Drops, [string]$Choice) {
    if ($Choice -eq 'merge') { $Owners['REPO::dramatis'] = 'eidetic' }
    elseif ($Choice -eq 'cut-e2d') { foreach ($ce in $crateEdges) { if ($ce.SrcRepo -eq 'eidetic' -and $ce.DstRepo -eq 'dramatis') { $Drops["$($ce.SrcId)->$($ce.DstPkg)"] = $true } } }
    elseif ($Choice -eq 'cut-d2e') { foreach ($ce in $crateEdges) { if ($ce.SrcRepo -eq 'dramatis' -and $ce.DstRepo -eq 'eidetic') { $Drops["$($ce.SrcId)->$($ce.DstPkg)"] = $true } } }
}

function Apply-SignalmanSplit([hashtable]$Owners) {
    foreach ($p in @('apps/signalman/Cargo.toml','apps/signalman-desktop/Cargo.toml','apps/signalman-records/Cargo.toml','apps/signalman-records/authority-guest/Cargo.toml','apps/linkboy/Cargo.toml','crates/station-route/Cargo.toml','crates/station-custody/Cargo.toml','crates/signalman-messages/Cargo.toml')) { $Owners["retinue::$p"] = 'signalman' }
}

function Apply-HostSplit([hashtable]$Owners, [hashtable]$Drops, [hashtable]$Extra) {
    $Drops['scenograph::crates/scenograph/Cargo.toml->mere-curation'] = $true
    $Owners['scenograph::crates/curation/Cargo.toml'] = 'mere'
    foreach ($p in @('host/crates/incipit/Cargo.toml','host/crates/incipit/graph/Cargo.toml','host/crates/incipit/session/Cargo.toml','host/crates/canvas/cartography/Cargo.toml','host/crates/platen/platen/Cargo.toml','host/crates/views/mere-view/Cargo.toml','host/crates/views/mere-overmap/Cargo.toml','host/crates/graphshell/graphshell-rdf-trail/Cargo.toml','host/ports/mere-cli/Cargo.toml','host/ports/mere-panel/Cargo.toml','host/ports/domain-store/Cargo.toml','host/ports/mere-resident/Cargo.toml')) { $Owners["graphshell::$p"] = 'mere' }
    foreach ($pkg in @('distillery','mere-mesh','esp','gemot','gemot-site','gemot-site-host','release-gateway','retinue','cambium-dialog','mere-pageload')) { $Drops["graphshell::host/ports/mere-resident/Cargo.toml->$pkg"] = $true }
    foreach ($pkg in @('mere','mere-shacl','pandect','incipit','incipit-graph','incipit-session','mere-cartography','mere-overmap','esp','mere-gather')) { $Drops["graphshell::host/crates/graphshell/graphshell-host/Cargo.toml->$pkg"] = $true }
    $Extra['mere->cambium'] = 'mere-host->cambium'; $Extra['mere->distillery'] = 'mere-host->esp'; $Extra['mere->inker'] = 'mere-host->mere-gather'
    foreach ($cut in @('script/authority-host/Cargo.toml->incipit-graph','graphshell/graphshell-client-tests/Cargo.toml->incipit','views/sheet-leaf/Cargo.toml->mere-cartography','system/ux-events/Cargo.toml->incipit-graph')) { $Drops["graphshell::host/crates/$cut"] = $true }
    $Owners['graphshell::host/crates/system/djinn-testkit/Cargo.toml'] = 'armillary'
    foreach ($p in @('host/ports/moot/Cargo.toml','host/ports/moot/examples/capsule-library/guest/Cargo.toml','host/ports/community-list/Cargo.toml','host/ports/community-list/authority-guest/Cargo.toml','host/crates/system/release-gateway/Cargo.toml')) { $Owners["graphshell::$p"] = 'gemot' }
    foreach ($p in @('host/crates/system/fetch/Cargo.toml','host/crates/system/fetch/ipfs/Cargo.toml','host/crates/system/smolweb-gateway/Cargo.toml','host/crates/system/friend-reads/Cargo.toml')) { $Owners["graphshell::$p"] = 'inker' }
    foreach ($cut in @('fetch/Cargo.toml->pandect','fetch/Cargo.toml->mere-transport','smolweb-gateway/Cargo.toml->retinue')) { $Drops["graphshell::host/crates/system/$cut"] = $true }
}

if ($Mode -eq 'baseline') {
    $g = Get-RepoGraph @{} @{} @{}
    Print-GraphSummary "BASELINE ($GitRef)" $g $true
    Write-Output "=== All repo-to-repo edges ==="
    foreach ($rk in ($g.Keys | Sort-Object)) {
        $e = $g[$rk]
        $top = if ($e.normal.Count -gt 0) { 'normal' } elseif ($e.optional.Count -gt 0) { 'optional' } else { 'dev' }
        $detail = @()
        foreach ($k in @('normal','optional','dev')) {
            if ($e[$k].Count -gt 0) { $detail += "${k}(" + (($e[$k] | Sort-Object) -join ',') + ")" }
        }
        Write-Output ("  [{0,-8}] {1,-16} -> {2,-16} | {3}" -f $top, $e.Src, $e.Dst, ($detail -join ' '))
    }
}
elseif ($Mode -eq 'patches') {
    Write-Output "=== [patch] declarations across repos ==="
    foreach ($id in ($manifests.Keys | Sort-Object)) {
        $m = $manifests[$id]
        if ($m.Patches.Count -gt 0) {
            Write-Output ("  {0} ({1}): {2}" -f $m.Repo, $m.RelPath, (($m.Patches | Sort-Object -Unique) -join ', '))
        }
    }
}
elseif ($Mode -eq 'single-consumers') {
    Write-Output "=== Library crates with 0 or 1 consuming crate across all repos ==="
    $inByPkg = @{}
    foreach ($id in $manifests.Keys) {
        $m = $manifests[$id]
        if ($m.Package -and -not (Is-VendoredPath $m.RelPath)) {
            $inByPkg[$m.Package] = [System.Collections.Generic.HashSet[string]]::new()
        }
    }
    foreach ($ce in $crateEdges) {
        if ($ce.SrcPkg -eq $ce.DstPkg) { continue }
        if ($inByPkg.ContainsKey($ce.DstPkg)) {
            [void]$inByPkg[$ce.DstPkg].Add("$($ce.SrcRepo)::$($ce.SrcPkg)")
        }
    }
    foreach ($pkg in ($inByPkg.Keys | Sort-Object)) {
        $id = $pkgIndex[$pkg]
        if (-not $id) { continue }
        $m = $manifests[$id]
        if ($m.RelPath -match '(^|/)(ports|apps|testing|probes|examples|guest|fixtures|support)/') { continue }
        $users = @($inByPkg[$pkg] | Sort-Object)
        if ($users.Count -le 1) {
            $uStr = if ($users.Count -eq 0) { 'NONE' } else { $users[0] }
            Write-Output ("  {0,-16} {1,-30} ({2}) -> used by: {3}" -f $m.Repo, $pkg, $m.RelPath, $uStr)
        }
    }
}
elseif ($Mode -eq 'claims') {
    $o = @{ 'dramatis::crates/dramatis-surface/Cargo.toml' = 'graphshell' }
    Print-GraphSummary "CLAIM B: dramatis-surface moved to graphshell" (Get-RepoGraph $o @{} @{}) $false
    foreach ($homeRepo in @('netrender', 'inker', 'cambium')) {
        $o2 = @{ 'genet::components/shared/document-session-api/Cargo.toml' = $homeRepo; 'genet::components/genet-host-api/Cargo.toml' = $homeRepo; 'genet::components/shared/source-splice/Cargo.toml' = $homeRepo }
        Print-GraphSummary "CORRECTION 1/4: contract group -> $homeRepo (execution-proof in wgpu-cue)" (Get-RepoGraph $o2 @{} @{}) $false
    }
    $o3 = @{ 'genet::components/shared/document-session-api/Cargo.toml' = 'netrender'; 'genet::components/genet-host-api/Cargo.toml' = 'netrender'; 'genet::components/shared/source-splice/Cargo.toml' = 'netrender'; 'wgpu-cue::support/execution-proof/Cargo.toml' = 'genet' }
    Print-GraphSummary "CORRECTION 4: contract group -> netrender AND execution-proof -> genet" (Get-RepoGraph $o3 @{} @{}) $false
    $o4 = @{ 'retinue::apps/signalman/Cargo.toml'='signalman'; 'retinue::apps/signalman-desktop/Cargo.toml'='signalman'; 'retinue::apps/signalman-records/Cargo.toml'='signalman'; 'retinue::apps/signalman-records/authority-guest/Cargo.toml'='signalman'; 'retinue::apps/linkboy/Cargo.toml'='signalman' }
    $g4 = Get-RepoGraph $o4 @{} @{}
    Write-Output "=== CORRECTION 3a: retinue outgoing after apps/signalman* move (station-route left) ==="
    foreach ($rk in ($g4.Keys | Where-Object { $_ -like 'retinue->*' } | Sort-Object)) {
        $e = $g4[$rk]; Write-Output ("  $rk :: normal=[$($e.normal -join ',')] opt=[$($e.optional -join ',')] dev=[$($e.dev -join ',')]")
    }
    foreach ($p in @('crates/station-route/Cargo.toml','crates/station-custody/Cargo.toml','crates/signalman-messages/Cargo.toml')) { $o4["retinue::$p"] = 'signalman' }
    $g5 = Get-RepoGraph $o4 @{} @{}
    Write-Output ("=== CORRECTION 3b: retinue outgoing after station-* also move: count=" + (@($g5.Keys | Where-Object { $_ -like 'retinue->*' })).Count)
}
elseif ($Mode -eq 'steps' -and $Order -eq 'optimal') {
    $owners = @{}; $drops = @{}; $extra = @{}
    $owners['dramatis::crates/dramatis-surface/Cargo.toml'] = 'graphshell'
    Print-GraphSummary "S1: Move dramatis-surface out of Dramatis" (Get-RepoGraph $owners $drops $extra) $false
    Apply-EideticDramatis $owners $drops $EideticDramatis
    Print-GraphSummary "S2: Eidetic + Dramatis ($EideticDramatis)" (Get-RepoGraph $owners $drops $extra) $false
    Apply-SignalmanSplit $owners
    Print-GraphSummary "S3: Extract Signalman + station-* out of Retinue" (Get-RepoGraph $owners $drops $extra) $false
    foreach ($p in @('components/shared/document-session-api/Cargo.toml','components/genet-host-api/Cargo.toml','components/shared/source-splice/Cargo.toml')) { $owners["genet::$p"] = 'netrender' }
    $owners['wgpu-cue::support/execution-proof/Cargo.toml'] = 'genet'
    foreach ($r in @('wgpu-graft', 'wgpu-scry', 'wgpu-weld', 'wgpu-cue')) { $owners["REPO::$r"] = 'wgpu-bridges' }
    Print-GraphSummary "S4: Contract group->Netrender, execution-proof->Genet, wgpu-*->wgpu-bridges" (Get-RepoGraph $owners $drops $extra) $false
    $drops['emblem::crates/pictograph/Cargo.toml->genet-livery'] = $true
    $owners['REPO::emblem'] = 'netrender'; $owners['graphshell::crates/tinct/Cargo.toml'] = 'netrender'
    Print-GraphSummary "S5: Emblem, Pictograph and Tinct -> Netrender" (Get-RepoGraph $owners $drops $extra) $false
    $owners['distillery::crates/athanor/Cargo.toml'] = 'turnstone'
    foreach ($g in @('gemot','mien','mooting')) { $drops["distillery::crates/distillery/Cargo.toml->${g}::dev"] = $true }
    Print-GraphSummary "S6: Distillery decision crate + decouple athanor and flora social test" (Get-RepoGraph $owners $drops $extra) $false
    Apply-HostSplit $owners $drops $extra
    Print-GraphSummary "S7: Host ownership split (Mere presentation, Djinn->Armillary, host stragglers)" (Get-RepoGraph $owners $drops $extra) $false
    $owners['inker::crates/script/didge/Cargo.toml'] = 'cambium'
    $drops['cambium::crates/forme/uxtree/Cargo.toml->inker'] = $true; $drops['cambium::crates/forme/uxtree/Cargo.toml->nematic'] = $true
    Print-GraphSummary "S8: Cambium <-> Inker inversion (script-didge->Cambium, uxtree inverted)" (Get-RepoGraph $owners $drops $extra) $false
    if ($ErrandTarget -eq 'inker') { $drops['inker::crates/gather/Cargo.toml->mere-transport::dev'] = $true; $owners['REPO::errand'] = 'inker' }
    elseif ($ErrandTarget -eq 'murm') { $owners['REPO::errand'] = 'murm' }
    Print-GraphSummary "S9: Errand -> $ErrandTarget" (Get-RepoGraph $owners $drops $extra) $false
    $owners['dramatis::crates/dramatis-surface/Cargo.toml'] = 'cambium'
    $owners['REPO::graphshell'] = 'cambium'; $owners['REPO::scenograph'] = 'cambium'
    Print-GraphSummary "S10: Fold Graphshell and Scenograph into Cambium (Seiche separate)" (Get-RepoGraph $owners $drops $extra) $false
    $owners['REPO::seiche'] = 'cambium'
    Print-GraphSummary "S11 (optional): Fold Seiche into Cambium/Scenograph" (Get-RepoGraph $owners $drops $extra) $false
}
elseif ($Mode -in @('steps', 'literal-steps')) {
    $owners = @{}; $drops = @{}; $extra = @{}
    $owners['dramatis::crates/dramatis-surface/Cargo.toml'] = 'graphshell'
    Print-GraphSummary "STEP 1: Move dramatis-surface out of Dramatis" (Get-RepoGraph $owners $drops $extra) $false
    Apply-EideticDramatis $owners $drops $EideticDramatis
    Print-GraphSummary "STEP 2: Eidetic + Dramatis ($EideticDramatis)" (Get-RepoGraph $owners $drops $extra) $false
    if ($Mode -eq 'steps') {
        foreach ($p in @('components/shared/document-session-api/Cargo.toml','components/genet-host-api/Cargo.toml','components/shared/source-splice/Cargo.toml')) { $owners["genet::$p"] = 'netrender' }
        $owners['wgpu-cue::support/execution-proof/Cargo.toml'] = 'genet'
    }
    foreach ($r in @('wgpu-graft', 'wgpu-scry', 'wgpu-weld', 'wgpu-cue')) { $owners["REPO::$r"] = 'wgpu-bridges' }
    Print-GraphSummary "STEP 3: wgpu-bridges ($Mode)" (Get-RepoGraph $owners $drops $extra) $false
    $drops['emblem::crates/pictograph/Cargo.toml->genet-livery'] = $true; $owners['REPO::emblem'] = 'netrender'
    Print-GraphSummary "STEP 4: Emblem + Pictograph -> Netrender" (Get-RepoGraph $owners $drops $extra) $false
    $owners['REPO::seiche'] = 'scenograph'
    Print-GraphSummary "STEP 5: Seiche -> Scenograph" (Get-RepoGraph $owners $drops $extra) $false
    if ($ErrandTarget -eq 'inker') {
        if ($Mode -eq 'steps') { $drops['inker::crates/gather/Cargo.toml->mere-transport::dev'] = $true }
        $owners['REPO::errand'] = 'inker'
    } elseif ($ErrandTarget -eq 'murm') { $owners['REPO::errand'] = 'murm' }
    Print-GraphSummary "STEP 6: Errand -> $ErrandTarget ($Mode)" (Get-RepoGraph $owners $drops $extra) $false
    if ($Mode -eq 'steps') {
        $owners['distillery::crates/athanor/Cargo.toml'] = 'turnstone'
        foreach ($g in @('gemot','mien','mooting')) { $drops["distillery::crates/distillery/Cargo.toml->${g}::dev"] = $true }
    }
    Print-GraphSummary "STEP 7: Distillery decision crate ($Mode)" (Get-RepoGraph $owners $drops $extra) $false
    if ($Mode -eq 'steps') {
        Apply-SignalmanSplit $owners
        Print-GraphSummary "STEP 8a: Signalman + station-* out of Retinue" (Get-RepoGraph $owners $drops $extra) $false
    }
    Apply-HostSplit $owners $drops $extra
    Print-GraphSummary "STEP 8b: Host ownership split completed ($Mode)" (Get-RepoGraph $owners $drops $extra) $true
    if ($Mode -eq 'steps') {
        $owners['graphshell::crates/tinct/Cargo.toml'] = 'netrender'; $owners['inker::crates/script/didge/Cargo.toml'] = 'cambium'
        $drops['cambium::crates/forme/uxtree/Cargo.toml->inker'] = $true; $drops['cambium::crates/forme/uxtree/Cargo.toml->nematic'] = $true
        Print-GraphSummary "STEP 8c: Cambium <-> Inker inversion" (Get-RepoGraph $owners $drops $extra) $true
    }
    $owners['dramatis::crates/dramatis-surface/Cargo.toml'] = 'cambium'
    $owners['REPO::graphshell'] = 'cambium'; $owners['REPO::scenograph'] = 'cambium'
    Print-GraphSummary "STEP 8: Fold Graphshell + Scenograph into Cambium ($Mode)" (Get-RepoGraph $owners $drops $extra) $true
}
