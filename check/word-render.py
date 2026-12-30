"""Read the actual LibreOffice-rendered PDF, check intact chart aspect/fit."""
import fitz,sys,pathlib
from PIL import Image
png=Image.open("m1-chart-1.png")
ratio=png.width/png.height
pdf=fitz.open(sys.argv[1]); found=[]
for page in pdf:
 for img in page.get_image_info():
  r=fitz.Rect(img["bbox"])
  if r.width<100 or r.height<100:continue
  assert r.x0>=-0.5 and r.y0>=-0.5 and r.x1<=page.rect.width+0.5 and r.y1<=page.rect.height+0.5,(r,page.rect)
  assert abs((r.width/r.height)/ratio-1)<.02,(r,ratio)
  found.append((page.number,r))
  page.get_pixmap(matrix=fitz.Matrix(1.5,1.5),alpha=False).save("m1-libreoffice-chart-page.png")
assert len(found)==1,found
print("LIBREOFFICE_DOCX_RENDER_PASS",len(pdf),"pages, full chart bounding rectangle",found)
