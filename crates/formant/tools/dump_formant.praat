# Usage: praat --run dump_formant.praat in.wav out.csv
form Dump
  sentence inFile x
  sentence outFile x
endform
s = Read from file: inFile$
f = To Formant (burg): 0, 5, 5500, 0.025, 50
n = Get number of frames
maxn = Get maximum number of formants
header$ = "frame,time,intensity,n"
for k to maxn
  header$ = header$ + ",F" + string$(k) + ",B" + string$(k)
endfor
writeFileLine: outFile$, header$
for i to n
  t = Get time from frame number: i
  nf = Get number of formants: i
  inten = 0
  row$ = string$(i) + "," + fixed$(t, 15) + "," + string$(inten) + "," + string$(nf)
  for k to maxn
    if k <= nf
      fk = Get value at time: k, t, "hertz", "linear"
      bk = Get bandwidth at time: k, t, "hertz", "linear"
      row$ = row$ + "," + string$(fk) + "," + string$(bk)
    else
      row$ = row$ + ",,"
    endif
  endfor
  appendFileLine: outFile$, row$
endfor
