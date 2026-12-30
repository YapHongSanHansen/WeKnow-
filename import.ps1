# Copies a pilot database from the old Next.js version. Stop Next.js first.
# -Legacy is the old project's folder. Only an isolated copy of its .data/pg
# is opened by PGlite. The export never goes through the PowerShell text pipeline.
param([string]$Name = 'imported.sqlite', [string]$Legacy = (Join-Path $PSScriptRoot '../unibridge'))
$ErrorActionPreference = 'Stop'
if ($Name -notmatch '^[a-zA-Z0-9_-]+\.sqlite$' -or $Name -eq 'demo.sqlite') {
    throw "Choose a new SQLite filename such as pilot.sqlite"
}
$legacyRoot = (Resolve-Path -LiteralPath $Legacy).Path
$source = (Resolve-Path -LiteralPath (Join-Path $legacyRoot '.data/pg')).Path
if (-not (Test-Path -LiteralPath (Join-Path $source 'PG_VERSION'))) { throw "Missing PGlite data" }
$data = (New-Item -ItemType Directory -Force -Path (Join-Path $PSScriptRoot '.data')).FullName
$destination = Join-Path $data $Name
if (Test-Path -LiteralPath $destination) { throw "Destination already exists. Pass -Name with a new filename." }
Push-Location -LiteralPath $PSScriptRoot
try {
    cargo build --locked --features ssr --bin unibridge
    if ($LASTEXITCODE -ne 0) { throw "Rust build failed" }
    $output = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $exe = (Resolve-Path -LiteralPath (Join-Path $output 'debug/unibridge.exe')).Path
    $temp = New-Item -ItemType Directory -Path (Join-Path $data ("snapshot-" + [guid]::NewGuid().ToString('N')))
    # PGlite is resolved from the old project's node_modules.
    Push-Location -LiteralPath $legacyRoot
    try {
        @"
import { PGlite } from '@electric-sql/pglite';
import { cpSync, readdirSync, lstatSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';

const [source, temp, destination, exe] = process.argv.slice(2);
const copy = join(temp, 'pg');
const versions = () => readdirSync(source, {recursive:true}).sort().map(name => {
    const info = lstatSync(join(source, name), {bigint:true});
    if (info.isSymbolicLink()) throw Error('linked database files are unsupported');
    return name + ':' + info.size + ':' + info.mtimeNs;
}).join('\n');

try {
    const before = versions();
    cpSync(source, copy, {recursive:true, errorOnExist:true, force:false});
    if (before !== versions()) throw Error('source changed');
    const pg = new PGlite(copy);
    const data = {};
    try {
        for (const table of ['users','providers','availability','bookings','reviews','reports','consult_events']) {
            data[table] = (await pg.query('SELECT * FROM public.' + table)).rows;
        }
    } finally {
        await pg.close();
    }
    // Pre-sign-in schemas have no password hashes or separate study level.
    for (const user of data.users) user.password_hash ??= null;
    for (const p of data.providers) {
        p.study_level ??= p.provider_type === 'staff' ? 'staff' :
            /^(phd|dphil)/i.test(p.course) ? 'phd' :
            /^(msc|ma |mba|llm|mres)/i.test(p.course) ? 'masters' : 'undergraduate';
    }
    const result = spawnSync(exe, ['import', destination], {
        input: JSON.stringify(data), stdio:['pipe','inherit','inherit'], windowsHide:true,
    });
    if (result.status !== 0) process.exitCode = 1;
} catch {
    console.error('Could not snapshot the local PGlite data. Stop Next.js and check the original database and installed Node dependencies.');
    process.exitCode = 1;
}
"@ | node --input-type=module - $source $temp.FullName $destination $exe
        if ($LASTEXITCODE -ne 0) { throw "Import failed" }
        Write-Output "Imported to $destination"
    } finally {
        Pop-Location
        $resolved = (Resolve-Path -LiteralPath $temp.FullName).Path
        if ((Split-Path -LiteralPath $resolved) -ne $data -or (Split-Path -Path $resolved -Leaf) -notmatch '^snapshot-[a-f0-9]{32}$') {
            throw "Unexpected snapshot path. Cleanup stopped."
        }
        Remove-Item -LiteralPath $resolved -Force -Recurse
    }
} finally {
    Pop-Location
}
