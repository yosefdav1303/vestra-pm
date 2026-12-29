from pathlib import Path, PurePosixPath
from zipfile import ZipFile
import posixpath
import xml.etree.ElementTree as ET
from io import BytesIO
from pptx import Presentation
from openpyxl import load_workbook
p = Path("forecast.pptx")
with ZipFile(p) as z:
    names = set(z.namelist())
    for name in names:
        if name.endswith((".xml",".rels")):
            xml = ET.fromstring(z.read(name))
            if name.endswith(".rels"):
                folder = "" if name=="_rels/.rels" else name.split("/_rels/")[0]
                for rel in xml:
                    assert rel.get("TargetMode") != "External"
                    expected = posixpath.normpath(posixpath.join(folder,rel.get("Target")))
                    assert expected in names, (name, expected)
    embeddings = [n for n in names if n.endswith(".xlsx")]
    assert len(embeddings) == 1
    wb = load_workbook(BytesIO(z.read(embeddings[0])))
    assert list(wb.active.values) == [("Period","Actual","Forecast"),("Jul",None,160000),("Aug",None,170000),("Sep",None,180000)]
pr = Presentation(p)
charts = [shape.chart for slide in pr.slides for shape in slide.shapes if shape.has_chart]
assert len(charts)==1
chart=charts[0]
assert [s.name for s in chart.series]==["Actual","Forecast"]
assert list(chart.series[1].values)==[160000,170000,180000]
assert list(chart.series[0].values)==[None,None,None]
texts="\n".join(shape.text for slide in pr.slides for shape in slide.shapes if shape.has_text_frame)
for token in ["$750,000","$180,000","40%","$510,000","$144,000","Assumptions:","not independently verified"]:
    assert token in texts, token
# Editing operations against native slide text and chart data, not a screenshot.
from pptx.chart.data import CategoryChartData
data=CategoryChartData()
data.categories=["Jul","Aug","Sep"]
data.add_series("Actual",[None,None,None])
data.add_series("Forecast",[160000,170000,181000])
chart.replace_data(data)
pr.slides[0].shapes[0].text="Edited test title"
pr.save("forecast-edit-check.pptx")
reopened=Presentation("forecast-edit-check.pptx")
assert reopened.slides[0].shapes[0].text=="Edited test title"
edited_chart=next(sh.chart for sl in reopened.slides for sh in sl.shapes if sh.has_chart)
assert list(edited_chart.series[1].values)==[160000,170000,181000]
print("PPTX_PACKAGE_UAT_PASS: relationships, missing actuals, oracle forecast, editable text and chart")
