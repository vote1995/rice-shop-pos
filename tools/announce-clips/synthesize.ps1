# Synthesizes the Thai word clips used by the payment announcement with the Windows
# OneCore voice "Microsoft Pattara" (Settings > Time & language > Speech > Add voices > Thai).
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools/announce-clips/synthesize.ps1 -OutDir <raw dir>
# Then: node tools/announce-clips/process.mjs <raw dir>   (trim, compress, normalize -> web/public/announce)
#
# ENCODING: this file MUST stay UTF-8 *with BOM*. Windows PowerShell 5.1 reads a BOM-less
# file in the ANSI code page (874 on a Thai system), which turns every Thai word below into
# mojibake ("เธชเธญเธ...") that the voice reads as "เทอ เทอ ..." (heard as "test test test").
# The guard after $clips refuses to synthesize when that happens.
param([Parameter(Mandatory = $true)][string]$OutDir)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.SpeechSynthesis.SpeechSynthesizer, Windows.Media.SpeechSynthesis, ContentType = WindowsRuntime]
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(-1) | Out-Null; $t.Result }

# clip file name -> Thai text (kept in sync with web/src/pos/announceNumber.ts)
$clips = [ordered]@{
    'received' = 'ได้รับเงิน'; 'baht' = 'บาท'; 'satang' = 'สตางค์'; 'queue' = 'คิว'
    'd0' = 'ศูนย์'; 'd1' = 'หนึ่ง'; 'd2' = 'สอง'; 'd3' = 'สาม'; 'd4' = 'สี่'
    'd5' = 'ห้า'; 'd6' = 'หก'; 'd7' = 'เจ็ด'; 'd8' = 'แปด'; 'd9' = 'เก้า'
    'sip' = 'สิบ'; 'yi' = 'ยี่'; 'et' = 'เอ็ด'
    'roi' = 'ร้อย'; 'phan' = 'พัน'; 'muen' = 'หมื่น'; 'saen' = 'แสน'
}
# Guard (written with code points so it works however this file was decoded): every word
# must be pure Thai (U+0E00-U+0E7F) and must not contain "เธ"/"เน" (U+0E40 U+0E18/U+0E19),
# the tell-tale start of UTF-8 Thai misread as code page 874.
foreach ($name in $clips.Keys) {
    $t = $clips[$name]
    $bad = ($t.ToCharArray() | Where-Object { [int]$_ -lt 0x0E00 -or [int]$_ -gt 0x0E7F }).Count -gt 0
    for ($i = 0; $i -lt $t.Length - 1; $i++) {
        if ([int]$t[$i] -eq 0x0E40 -and ([int]$t[$i + 1] -eq 0x0E18 -or [int]$t[$i + 1] -eq 0x0E19)) { $bad = $true }
    }
    if ($bad) { throw "Clip '$name' text is garbled - save this script as UTF-8 with BOM (see header)" }
}
$voice = [Windows.Media.SpeechSynthesis.SpeechSynthesizer]::AllVoices | Where-Object { $_.Language -eq 'th-TH' } | Select-Object -First 1
if (-not $voice) { throw 'No th-TH voice installed' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$synth = New-Object Windows.Media.SpeechSynthesis.SpeechSynthesizer
$synth.Voice = $voice
# The Thai voice is slow (a bare "ได้รับเงิน" takes ~2 s): speak faster, pitch unchanged.
$synth.Options.SpeakingRate = 1.35
foreach ($name in $clips.Keys) {
    # a trailing period makes the Thai voice read the bare word once, briefly (without it single words come out long, sometimes twice)
    $stream = Await ($synth.SynthesizeTextToStreamAsync($clips[$name] + '.')) ([Windows.Media.SpeechSynthesis.SpeechSynthesisStream])
    $in = [System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($stream)
    $path = Join-Path $OutDir "$name.wav"
    $fs = [System.IO.File]::Create($path)
    $in.CopyTo($fs); $fs.Close(); $in.Close()
    "{0,-9} {1} bytes  ({2})" -f $name, (Get-Item $path).Length, $clips[$name]
}
"voice: $($voice.DisplayName)"
