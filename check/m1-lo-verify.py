"""Verify LibreOffice actual headless open/resave keeps editable chart values."""
import pathlib,sys,zipfile
from pptx import Presentation
def charts(path):
 p=Presentation(path)
 return [shape.chart for slide in p.slides for shape in slide.shapes if shape.has_chart]
def equal(a,b):
 if a is None or b is None:return a is b
 return abs(a-b)<=max(abs(a),abs(b),1)*1e-9
for name in ("m1-forecast.pptx","m1-forecast-edit-probe.pptx"):
 source=pathlib.Path(name);roundtrip=pathlib.Path("lo-roundtrip")/name
 assert source.is_file() and roundtrip.is_file(),name
 a,b=charts(source),charts(roundtrip)
 assert len(a)==len(b)==3,(name,len(a),len(b))
 for i,(ca,cb) in enumerate(zip(a,b)):
  assert len(ca.series)==len(cb.series),(name,i)
  for j,(sa,sb) in enumerate(zip(ca.series,cb.series)):
   va,vb=list(sa.values),list(sb.values)
   assert len(va)==len(vb),(name,i,j,len(va),len(vb))
   assert all(equal(x,y) for x,y in zip(va,vb)),(name,i,j,va,vb)
 with zipfile.ZipFile(roundtrip) as z:
  embedded=[n for n in z.namelist() if n.startswith("ppt/embeddings/") and n.endswith(".xlsx")]
  print("LIBREOFFICE_RESAVE_EMBEDDED_WORKBOOK_COUNT",name,len(embedded))
 print("LIBREOFFICE_OPEN_RESAVE_NATIVE_CHART_DATA_PASS",name,[len(c.series) for c in b],len(embedded))

# The actual UNO-edited deck must preserve every chart/series/gap except the single intended point.
source=pathlib.Path("m1-forecast.pptx");edited=pathlib.Path("m1-lo-native-edit.pptx")
if edited.is_file():
 a,b=charts(source),charts(edited);assert len(a)==len(b)==3
 diffs=[]
 for i,(ca,cb) in enumerate(zip(a,b)):
  assert len(ca.series)==len(cb.series)
  for j,(sa,sb) in enumerate(zip(ca.series,cb.series)):
   va,vb=list(sa.values),list(sb.values);assert len(va)==len(vb)
   for k,(x,y) in enumerate(zip(va,vb)):
    if not equal(x,y):diffs.append((i,j,k,x,y))
 assert len(diffs)==1 and diffs[0][:3]==(0,1,35),diffs
 assert abs(diffs[0][4]-diffs[0][3]-43210)<=1e-4,diffs
 print("LIBREOFFICE_ACTUAL_EDIT_CROSS_APP_VERIFY_PASS",diffs)
else:
 print("LIBREOFFICE_ACTUAL_EDIT_CROSS_APP_VERIFY_NOT_RUN")
