use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};
const A:&str="http://schemas.openxmlformats.org/drawingml/2006/main";
const P:&str="http://schemas.openxmlformats.org/presentationml/2006/main";
const R:&str="http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const C:&str="http://schemas.openxmlformats.org/drawingml/2006/chart";
const S:&str="http://schemas.openxmlformats.org/spreadsheetml/2006/main";
type Parts=Vec<(String,Vec<u8>)>;
fn esc(s:&str)->String { s.chars().filter(|c| !c.is_control() || matches!(c,'\n'|'\r'|'\t')).collect::<String>().replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;") }
fn add(p:&mut Parts,n:impl Into<String>,x:String){p.push((n.into(),format!(r#"<?xml version="1.0" encoding="UTF-8"?>{x}"#).into_bytes()));}
fn zip(p:Parts)->Result<Vec<u8>,String>{let mut z=ZipWriter::new(Cursor::new(Vec::new()));for(n,b)in p{z.start_file(n,SimpleFileOptions::default()).map_err(|e|e.to_string())?;z.write_all(&b).map_err(|e|e.to_string())?;}Ok(z.finish().map_err(|e|e.to_string())?.into_inner())}
fn rels(items:&[(&str,&str,&str)])->String{let rows=items.iter().map(|(id,t,to)|format!(r#"<Relationship Id="{id}" Type="{R}/{t}" Target="{to}"/>"#)).collect::<String>();format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rows}</Relationships>"#)}
fn types(items:&[(String,String)],extra:&str)->String{let rows=items.iter().map(|(n,t)|format!(r#"<Override PartName="/{n}" ContentType="{t}"/>"#)).collect::<String>();format!(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{extra}{rows}</Types>"#)}
fn ns()->String{format!(r#"xmlns:a="{A}" xmlns:p="{P}" xmlns:r="{R}""#)}
fn group()->&'static str{r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#}
fn textbox(id:u32,y:u32,h:u32,size:u32,color:&str,words:&str)->String{
 let body=words.lines().map(|l|format!(r#"<a:p><a:r><a:rPr lang="en-US" sz="{size}"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>"#,esc(l))).collect::<String>();
 format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Text {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="500000" y="{y}"/><a:ext cx="11200000" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>{body}<a:p/></p:txBody></p:sp>"#)
}
#[derive(Debug)]struct Point{period:String,actual:Option<f64>,forecast:Option<f64>}
struct Slide{title:String,body:String,points:Vec<Point>}
fn points(body:&str)->Vec<Point>{
 fn cells(l:&str)->Vec<&str>{l.trim().trim_matches('|').split('|').map(str::trim).collect()}
 fn num(s:&str)->Option<Option<f64>>{if s.is_empty(){Some(None)}else{s.parse::<f64>().ok().filter(|x|x.is_finite()).map(Some)}}
 let lines:Vec<_>=body.lines().collect();
 if !lines.iter().any(|l|l.starts_with("Source:"))||!lines.iter().any(|l|l.starts_with("Assumptions:")){return vec![];}
 let Some(at)=lines.iter().position(|l|cells(l).iter().map(|s|s.to_ascii_lowercase()).collect::<Vec<_>>()==["period","actual","forecast"])else{return vec![];};
 if lines.get(at+1).is_none_or(|l| { let v=cells(l); v.len()!=3 || v.iter().any(|s| s.trim_matches(':').len()<3 || !s.trim_matches(':').chars().all(|c| c=='-')) }) {return vec![];}
 let mut result=Vec::new();
 for l in lines.iter().skip(at+2).take_while(|l|l.trim().starts_with('|')){
 let v=cells(l);if v.len()!=3||v[0].is_empty()||result.len()>=20{return vec![];}
 let(Some(actual),Some(forecast))=(num(v[1]),num(v[2]))else{return vec![];};
 if actual.is_none()&&forecast.is_none(){return vec![];}
 result.push(Point{period:v[0].into(),actual,forecast});}
 result
}
fn slides(title:&str,body:&str,allow_charts:bool)->Result<Vec<Slide>,String>{
 let mut sections=vec![(title.to_owned(),String::new())];
 for l in body.lines(){if let Some(h)=l.strip_prefix("## "){sections.push((h.to_owned(),String::new()));}else{let b=&mut sections.last_mut().unwrap().1;b.push_str(l);b.push('\n');}}
 let mut result=Vec::new();
 for(title,body)in sections{
 let mut page=String::new();let mut n=0;
 for l in body.lines(){for chars in l.chars().collect::<Vec<_>>().chunks(75){if n==9{result.push(Slide{title:title.clone(),body:std::mem::take(&mut page),points:vec![]});n=0;}page.extend(chars);page.push('\n');n+=1;}}
 if !page.is_empty()||result.is_empty(){result.push(Slide{title:title.clone(),body:page,points:vec![]});}
 let ps=if allow_charts{points(&body)}else{vec![]};if !ps.is_empty(){let detail=body.lines().filter(|l|l.starts_with("Source:")||l.starts_with("Assumptions:")).collect::<Vec<_>>().join("\n");
 if detail.chars().count()<=300{result.push(Slide{title,body:detail,points:ps});}}
 }
 if result.len()>60||result.iter().any(|s|s.title.chars().count()>110){return Err("Presentation too large; request a shorter deck.".into());}Ok(result)
}
fn workbook(ps:&[Point])->Result<Vec<u8>,String>{
 let mut p=Vec::new();let pref="application/vnd.openxmlformats-officedocument.spreadsheetml.";
 add(&mut p,"[Content_Types].xml",types(&[("xl/workbook.xml".into(),format!("{pref}sheet.main+xml")),("xl/worksheets/sheet1.xml".into(),format!("{pref}worksheet+xml"))],""));
 add(&mut p,"_rels/.rels",rels(&[("rId1","officeDocument","xl/workbook.xml")]));
 add(&mut p,"xl/workbook.xml",format!(r#"<workbook xmlns="{S}" xmlns:r="{R}"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#));
 add(&mut p,"xl/_rels/workbook.xml.rels",rels(&[("rId1","worksheet","worksheets/sheet1.xml")]));
 let cell=|addr:&str,txt:&str|format!(r#"<c r="{addr}" t="inlineStr"><is><t>{}</t></is></c>"#,esc(txt));
 let mut rows=format!(r#"<row r="1">{}{}{}</row>"#,cell("A1","Period"),cell("B1","Actual"),cell("C1","Forecast"));
 for(i,p)in ps.iter().enumerate(){let n=i+2;rows.push_str(&format!(r#"<row r="{n}">{}"#,cell(&format!("A{n}"),&p.period)));for(col,v)in[("B",p.actual),("C",p.forecast)]{if let Some(v)=v{rows.push_str(&format!(r#"<c r="{col}{n}"><v>{v}</v></c>"#));}}rows.push_str("</row>");}
 add(&mut p,"xl/worksheets/sheet1.xml",format!(r#"<worksheet xmlns="{S}"><sheetData>{rows}</sheetData></worksheet>"#));zip(p)
}
fn chart(ps:&[Point])->String{
 let n=ps.len();let end=n+1;let cats=ps.iter().enumerate().map(|(i,p)|format!(r#"<c:pt idx="{i}"><c:v>{}</c:v></c:pt>"#,esc(&p.period))).collect::<String>();
 let mut series=String::new();
 for(i,col,label,color)in[(0,"B","Actual","2563EB"),(1,"C","Forecast","D97706")]{
 let vals=ps.iter().enumerate().filter_map(|(j,p)|(if i==0{p.actual}else{p.forecast}).map(|v|format!(r#"<c:pt idx="{j}"><c:v>{v}</c:v></c:pt>"#))).collect::<String>();
 let a=format!("Data!$A$2:$A${end}");let b=format!("Data!${col}$2:${col}${end}");let tx=format!("Data!${col}$1");
 series.push_str(&format!(r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx><c:strRef><c:f>{tx}</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{label}</c:v></c:pt></c:strCache></c:strRef></c:tx><c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></c:spPr><c:cat><c:strRef><c:f>{a}</c:f><c:strCache><c:ptCount val="{n}"/>{cats}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>{b}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{n}"/>{vals}</c:numCache></c:numRef></c:val></c:ser>"#));}
 format!(r#"<c:chartSpace xmlns:c="{C}" xmlns:a="{A}" xmlns:r="{R}"><c:chart><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{series}<c:axId val="10"/><c:axId val="20"/></c:barChart><c:catAx><c:axId val="10"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:axPos val="b"/><c:crossAx val="20"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/></c:catAx><c:valAx><c:axId val="20"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:axPos val="l"/><c:majorGridlines/><c:crossAx val="10"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx></c:plotArea><c:legend><c:legendPos val="b"/><c:layout/></c:legend><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#)
}
#[cfg(test)]
pub(super) fn bytes(title:&str,body:&str)->Result<Vec<u8>,String>{
 bytes_checked(title,body,false)
}
pub(super) fn bytes_checked(title:&str,body:&str,required:bool)->Result<Vec<u8>,String>{
 bytes_impl(title,body,required,true)
}
/// Workflow text is not a verified data source. Render editable text without
/// synthesizing charts or embedded workbooks from model-authored numbers.
pub(super) fn bytes_text_only(title:&str,body:&str)->Result<Vec<u8>,String>{
 bytes_impl(title,body,false,false)
}
fn bytes_impl(title:&str,body:&str,required:bool,allow_charts:bool)->Result<Vec<u8>,String>{
 let slides=slides(title,body,allow_charts)?;
 if required && !slides.iter().any(|slide| !slide.points.is_empty()) {
     return Err("Requested chart could not be created: the model did not provide a valid Actual/Forecast chart table with source and assumptions. Retry with complete source data; no presentation was saved.".into());
 }let mut p=Vec::new();let pref="application/vnd.openxmlformats-officedocument.presentationml.";
 let mut o:Vec<(String,String)>=[("ppt/presentation.xml","presentation.main+xml"),("ppt/slideMasters/slideMaster1.xml","slideMaster+xml"),("ppt/slideLayouts/slideLayout1.xml","slideLayout+xml")].into_iter().map(|(n,t)|(n.into(),format!("{pref}{t}"))).collect();
 add(&mut p,"_rels/.rels",rels(&[("rId1","officeDocument","ppt/presentation.xml")]));
 let list=(1..=slides.len()).map(|i|format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#,255+i,i+1)).collect::<String>();
 add(&mut p,"ppt/presentation.xml",format!(r#"<p:presentation {}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{list}</p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#,ns()));
 let mut links=vec![("rId1".to_owned(),"slideMaster","slideMasters/slideMaster1.xml".to_owned())];
 for i in 1..=slides.len(){links.push((format!("rId{}",i+1),"slide",format!("slides/slide{i}.xml")));}
 add(&mut p,"ppt/_rels/presentation.xml.rels",rels(&links.iter().map(|(a,b,c)|(a.as_str(),*b,c.as_str())).collect::<Vec<_>>()));
 let clr=r#"<p:clrMap accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" bg1="lt1" bg2="lt2" folHlink="folHlink" hlink="hlink" tx1="dk1" tx2="dk2"/>"#;
 add(&mut p,"ppt/slideMasters/slideMaster1.xml",format!(r#"<p:sldMaster {}><p:cSld><p:spTree>{}</p:spTree></p:cSld>{clr}<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"#,ns(),group()));
 add(&mut p,"ppt/slideMasters/_rels/slideMaster1.xml.rels",rels(&[("rId1","slideLayout","../slideLayouts/slideLayout1.xml"),("rId2","theme","../theme/theme1.xml")]));
 add(&mut p,"ppt/slideLayouts/slideLayout1.xml",format!(r#"<p:sldLayout {} type="blank" preserve="1"><p:cSld name="Blank"><p:spTree>{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,ns(),group()));
 add(&mut p,"ppt/slideLayouts/_rels/slideLayout1.xml.rels",rels(&[("rId1","slideMaster","../slideMasters/slideMaster1.xml")]));
 o.push(("ppt/theme/theme1.xml".into(),"application/vnd.openxmlformats-officedocument.theme+xml".into()));
 let colors=[("dk1","172033"),("lt1","FFFFFF"),("dk2","334155"),("lt2","F1F5F9"),("accent1","2563EB"),("accent2","D97706"),("accent3","059669"),("accent4","7C3AED"),("accent5","0891B2"),("accent6","DC2626"),("hlink","2563EB"),("folHlink","7C3AED")].into_iter().map(|(n,v)|format!(r#"<a:{n}><a:srgbClr val="{v}"/></a:{n}>"#)).collect::<String>();
 let fill=r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;let ln=format!(r#"<a:ln w="12700">{fill}<a:prstDash val="solid"/></a:ln>"#);
 add(&mut p,"ppt/theme/theme1.xml",format!(r#"<a:theme xmlns:a="{A}" name="Vestra"><a:themeElements><a:clrScheme name="Vestra">{colors}</a:clrScheme><a:fontScheme name="Vestra"><a:majorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Vestra"><a:fillStyleLst>{}</a:fillStyleLst><a:lnStyleLst>{}</a:lnStyleLst><a:effectStyleLst>{}</a:effectStyleLst><a:bgFillStyleLst>{}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#,fill.repeat(3),ln.repeat(3),r#"<a:effectStyle><a:effectLst/></a:effectStyle>"#.repeat(3),fill.repeat(3)));
 for(idx,s)in slides.iter().enumerate(){
 let i=idx+1;let name=format!("ppt/slides/slide{i}.xml");o.push((name.clone(),format!("{pref}slide+xml")));
 let mut shapes=textbox(2,300000,1200000,3000,"172033",&s.title);
 let mut ls=vec![("rId1","slideLayout","../slideLayouts/slideLayout1.xml".to_owned())];
 if s.points.is_empty(){shapes.push_str(&textbox(3,1550000,4700000,2000,"334155",&s.body));}else{
 shapes.push_str(&format!(r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="3" name="Editable chart"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="500000" y="1450000"/><a:ext cx="11200000" cy="3700000"/></p:xfrm><a:graphic><a:graphicData uri="{C}"><c:chart xmlns:c="{C}" r:id="rId2"/></a:graphicData></a:graphic></p:graphicFrame>"#));
 shapes.push_str(&textbox(4,5250000,1000000,1400,"334155",&s.body));ls.push(("rId2","chart",format!("../charts/chart{i}.xml")));
 let cn=format!("ppt/charts/chart{i}.xml");o.push((cn.clone(),"application/vnd.openxmlformats-officedocument.drawingml.chart+xml".into()));add(&mut p,cn,chart(&s.points));add(&mut p,format!("ppt/charts/_rels/chart{i}.xml.rels"),rels(&[("rId1","package",&format!("../embeddings/data{i}.xlsx"))]));p.push((format!("ppt/embeddings/data{i}.xlsx"),workbook(&s.points)?));}
 shapes.push_str(&textbox(5,6410000,340000,1100,"64748B","Vestra Bot draft • Model-provided figures are not independently verified"));
 add(&mut p,name,format!(r#"<p:sld {}><p:cSld><p:spTree>{}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,ns(),group()));
 add(&mut p,format!("ppt/slides/_rels/slide{i}.xml.rels"),rels(&ls.iter().map(|(a,b,c)|(*a,*b,c.as_str())).collect::<Vec<_>>()));}
 add(&mut p,"[Content_Types].xml",types(&o,r#"<Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/>"#));zip(p)
}
#[cfg(test)]mod tests{
 use super::*;use std::io::Read;
 #[test]fn forecast_chart_matches_embedded_values(){
 let data="## Revenue (synthetic)\n| Period | Actual | Forecast |\n| --- | --- | --- |\n| Q1 | 100 | |\n| Q2 | | 125.5 |\nSource: synthetic fixture\nAssumptions: example only";
 let mut deck=zip::ZipArchive::new(Cursor::new(bytes("Forecast",data).unwrap())).unwrap();
 let mut read=|name:&str|{let mut v=Vec::new();deck.by_name(name).unwrap().read_to_end(&mut v).unwrap();v};
 let chart=String::from_utf8(read("ppt/charts/chart3.xml")).unwrap();
 assert!(chart.contains("<c:v>100</c:v>")&&chart.contains("<c:v>125.5</c:v>")&&chart.contains("Data!$A$2:$A$3"));
 let wb=read("ppt/embeddings/data3.xlsx");let mut wb=zip::ZipArchive::new(Cursor::new(wb)).unwrap();let mut sheet=String::new();wb.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut sheet).unwrap();
 assert!(sheet.contains(r#"<c r="B2"><v>100</v></c>"#)&&sheet.contains(r#"<c r="C3"><v>125.5</v></c>"#));assert!(!sheet.contains(r#"r="C2""#)&&!sheet.contains(r#"r="B3""#));
 assert!(bytes_checked("Forecast","No data",true).is_err());assert!(bytes_checked("Forecast",data,true).is_ok());assert!(points(&data.replace("125.5","unknown")).is_empty());assert!(points(&data.replace("Source:","From:")).is_empty());
 }}
