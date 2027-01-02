"""Actual LibreOffice UNO chart data edit and save/reopen, synthetic deck only."""
import os,sys,time,math
import uno
from com.sun.star.beans import PropertyValue
def prop(name,value):
 p=PropertyValue();p.Name=name;p.Value=value;return p
local=uno.getComponentContext();resolver=local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver",local)
context=None
for _ in range(40):
 try:
  context=resolver.resolve("uno:socket,host=127.0.0.1,port=20123;urp;StarOffice.ComponentContext");break
 except Exception:
  time.sleep(.5)
assert context is not None,"Could not connect to actual LibreOffice UNO app"
sm=context.ServiceManager;desktop=sm.createInstanceWithContext("com.sun.star.frame.Desktop",context)
def load(path):
 doc=desktop.loadComponentFromURL(uno.systemPathToFileUrl(os.path.abspath(path)),"_blank",0,(prop("Hidden",True),prop("ReadOnly",False),prop("UpdateDocMode",0)))
 assert doc is not None,"LibreOffice did not open the deck"
 return doc
def chart_models(doc):
 pages=doc.getDrawPages();found=[]
 for i in range(pages.getCount()):
  page=pages.getByIndex(i)
  for j in range(page.getCount()):
   shape=page.getByIndex(j)
   if shape.getShapeType()=="com.sun.star.drawing.OLE2Shape":
    try:
     model=shape.getPropertyValue("Model")
     data=model.getData()
     matrix=data.getData()
     if matrix:found.append((model,data))
    except Exception:
     continue
 return found
def matrix(data):return [list(row) for row in data.getData()]
def same(a,b):
 if math.isnan(a) or math.isnan(b):return math.isnan(a) and math.isnan(b)
 return abs(a-b)<=max(abs(a),abs(b),1)*1e-9
target=float(sys.argv[2]);changed=target+43210
source=sys.argv[1];out=sys.argv[3]
doc=load(source);models=chart_models(doc)
assert len(models)==3,("expected three actual editable charts",len(models))
data=models[0][1];before=matrix(data)
places=[(r,c) for r,row in enumerate(before) for c,value in enumerate(row) if math.isfinite(value) and same(value,target)]
assert len(places)==1,("forecast point not unique",target,places)
r,c=places[0];expected=[row[:] for row in before];expected[r][c]=changed
data.setData(tuple(tuple(row) for row in expected))
after=matrix(data)
assert len(after)==len(expected) and all(len(a)==len(b) and all(same(x,y) for x,y in zip(a,b)) for a,b in zip(after,expected)),("actual UNO edit mismatch",r,c)
print("LIBREOFFICE_ACTUAL_CHART_EDIT_PASS",r,c,target,changed,flush=True)
factory=sm.createInstanceWithContext("com.sun.star.document.FilterFactory",context)
filters=set(factory.getElementNames());names=["Impress MS PowerPoint 2007 XML","Impress Office Open XML"]
filter_name=next((n for n in names if n in filters),None)
assert filter_name,("PPTX filter unavailable",names)
doc.storeToURL(uno.systemPathToFileUrl(os.path.abspath(out)),(prop("FilterName",filter_name),prop("Overwrite",True)))
try:doc.close(True)
except Exception:doc.dispose()
reopened=load(out);models=chart_models(reopened);assert len(models)==3
actual=matrix(models[0][1])
assert len(actual)==len(expected) and all(len(a)==len(b) and all(same(x,y) for x,y in zip(a,b)) for a,b in zip(actual,expected)),"LO edited chart changed after actual save/reopen"
print("LIBREOFFICE_ACTUAL_CHART_SAVE_REOPEN_PASS",out,filter_name,flush=True)
try:reopened.close(True)
except Exception:reopened.dispose()
desktop.terminate()
