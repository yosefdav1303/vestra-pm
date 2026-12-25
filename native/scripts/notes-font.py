"""Builds native/assets/VestraNotes*.ttf: one family for the text of a note.
A rune text field takes one family, so its headings (Manrope 600) ride along as the
family's weight 100, which no text uses: a face with a heavier number would be taken for bold.  pip install fonttools"""
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
src,out=sys.argv[1],sys.argv[2]
def name(t,style,ps):
    n=t['name']
    n.names=[r for r in n.names if r.nameID in (0,13,14) or r.nameID>255]
    for i,v in ((1,'Vestra Notes' if style=='Regular' else 'Vestra Notes '+style),(2,'Regular'),(3,ps),(4,'Vestra Notes '+style),(6,ps),(16,'Vestra Notes'),(17,style)):
        n.setName(v,i,3,1,0x409)
b=instancer.instantiateVariableFont(TTFont(src+'/DMSans.ttf'),{'wght':(100,400,800)})
if 'STAT' in b: del b['STAT']
b['fvar'].instances=[]
name(b,'Regular','VestraNotes-Regular'); b.save(out+'/VestraNotes.ttf')
h=instancer.instantiateVariableFont(TTFont(src+'/Manrope.ttf'),{'wght':600})
if 'STAT' in h: del h['STAT']
em=h['head'].unitsPerEm
for g,(w,l) in list(h['hmtx'].metrics.items()):
    if w: h['hmtx'].metrics[g]=(w-round(em*0.01),l)
h['OS/2'].usWeightClass=100
h['OS/2'].fsSelection=(h['OS/2'].fsSelection&~0x21)|0x40
h['head'].macStyle=0
name(h,'Heading','VestraNotes-Heading'); h.save(out+'/VestraNotesHeading.ttf')
