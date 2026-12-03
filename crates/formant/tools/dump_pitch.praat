# Usage: praat --run dump_pitch.praat in.wav out.csv
form Dump
  sentence inFile x
  sentence outFile x
endform
s = Read from file: inFile$
p = To Pitch (filtered autocorrelation): 0, 50, 800, 15, "no", 0.03, 0.09, 0.50, 0.055, 0.35, 0.14
n = Get number of frames
writeFileLine: outFile$, "frame,time,f0"
for i to n
  t = Get time from frame number: i
  f = Get value in frame: i, "Hertz"
  if f = undefined
    f$ = ""
  else
    f$ = string$(f)
  endif
  appendFileLine: outFile$, string$(i) + "," + fixed$(t, 15) + "," + f$
endfor
