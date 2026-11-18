use serde_json::Value;
use tauri::Manager;
use std::path::PathBuf;
fn txt(v:&Value,key:&str)->String {match v.get(key){Some(Value::String(s))=>s.clone(),Some(v) if !v.is_null()=>v.to_string(),_=>String::new()}}
// Converte o texto para a codificação WinAnsi do PDF.
// Helvetica / WinAnsi suporta os acentos portugueses sem substituir por '?'.
fn winansi_pdf_string(s: &str) -> Vec<u8> {
 let mut out=Vec::new();
 for c in s.chars() {
  let byte=match c {
   '\\'=>Some(b'\\'), '('=>Some(b'('), ')'=>Some(b')'),
   '\n'|'\r'|'\t'=>Some(b' '),
   c if c.is_ascii()=>Some(c as u8),
   c if ('\u{00A0}'..='\u{00FF}').contains(&c)=>Some(c as u32 as u8),
   '€'=>Some(0x80),'‘'=>Some(0x91),'’'=>Some(0x92),
   '“'=>Some(0x93),'”'=>Some(0x94),'•'=>Some(0x95),
   '–'=>Some(0x96),'—'=>Some(0x97),'…'=>Some(0x85),
   _=>None
  };
  if let Some(b)=byte {
   if b==b'\\'||b==b'('||b==b')' {out.push(b'\\');}
   out.push(b);
  }else {out.push(b' ');} // caractere fora do repertorio da fonte
 }
 out
}
pub fn make_pdf(lines:&[String])->Vec<u8>{
 const PAGE_LINES:usize=45;
 let pages:Vec<&[String]>=if lines.is_empty(){vec![lines]}else{lines.chunks(PAGE_LINES).collect()};
 let mut objects:Vec<Vec<u8>>=Vec::new();
 // 1 catalog, 2 pages tree, 3 font, page/content pair per page.
 objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
 let kids=(0..pages.len()).map(|i|format!("{} 0 R",4+i*2)).collect::<Vec<_>>().join(" ");
 objects.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>",kids,pages.len()).into_bytes());
 objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec());
 for (i,page) in pages.iter().enumerate(){
  let content_obj=5+i*2;
  objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",content_obj).into_bytes());
  let mut content=b"BT /F1 10 Tf 40 792 Td 16 TL ".to_vec();
  for l in *page{content.push(b'(');content.extend(winansi_pdf_string(l));content.extend_from_slice(b") Tj T* ");}
  content.extend_from_slice(b"ET");
  let mut obj=format!("<< /Length {} >>\nstream\n",content.len()).into_bytes();
  obj.extend_from_slice(&content);obj.extend_from_slice(b"\nendstream");objects.push(obj);
 }
 let mut out=b"%PDF-1.4\n".to_vec();let mut offsets=vec![0];
 for (idx,obj) in objects.iter().enumerate(){offsets.push(out.len());out.extend_from_slice(format!("{} 0 obj\n",idx+1).as_bytes());out.extend_from_slice(obj);out.extend_from_slice(b"\nendobj\n");}
 let xref=out.len();out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n",offsets.len()).as_bytes());
 for off in offsets.iter().skip(1){out.extend_from_slice(format!("{:010} 00000 n \n",off).as_bytes());}
 out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",offsets.len(),xref).as_bytes());out
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test]
 fn accents_winansi(){
  assert_eq!(winansi_pdf_string("Alumínio – Papelão"), b"Alum\xednio \x96 Papel\xe3o");
  assert!(make_pdf(&["Alumínio – Papelão".into()]).windows(7).any(|x|x==b"Alum\xednio"));
 }
}
pub fn make_and_open(app:&tauri::AppHandle,kind:&str,id:i64,data:&Value)->Result<Value,String>{
 let mut lines=vec![format!("RECYCLING SYSTEM INDUSTRIAL - {} {}",kind.to_uppercase(),id),"Documento operacional (não é nota fiscal eletrônica)".into(),"".into()];
 if kind=="client" {lines.push(format!("Cliente: {} {}",txt(data,"first_name"),txt(data,"last_name")));lines.push(format!("CPF/CNPJ: {}",txt(data,"document")));}
 else if kind=="sale" {lines.push(format!("Documento: {}",txt(data,"invoice_number")));lines.push(format!("Data: {}",txt(data,"created_at")));lines.push(format!("Cliente: {}",txt(data,"client_name")));
  for line in data["lines"].as_array().into_iter().flatten(){lines.push(format!("{} - {} g - {} centavos",txt(line,"designation"),txt(line,"weight_grams"),txt(line,"total_cents")));}
  lines.push(format!("TOTAL: R$ {:.2}",data["total_cents"].as_i64().unwrap_or(0) as f64/100.));
 }else{return Err("INVALID_PDF".into())}
 let documents:PathBuf=app.path().document_dir().map_err(|e|e.to_string())?;
 let folder=documents.join("Recycling System");std::fs::create_dir_all(&folder).map_err(|e|e.to_string())?;
 let dest=folder.join(format!("Recycling-{}-{}.pdf",kind,id));std::fs::write(&dest,make_pdf(&lines)).map_err(|e|e.to_string())?;
 opener::open(&dest).map_err(|e|format!("PDF_SAVED_OPEN_FAILED: {e}"))?;
 Ok(Value::String(dest.to_string_lossy().to_string()))
}


/// Layout de relatórios operacionais inspirado na maquete: marca, tons verdes,
/// tabela com linhas alternadas, valores em reais e totais no final.
/// Lines: "@header|...", "@row|...", "@total|...", "@note|...".
pub fn make_report_styled(title:&str,period:&str,lines:&[String])->(Vec<u8>,usize){
 const LOGO:&[u8]=include_bytes!("../icons/report-logo.jpg");
 const LOGO_W:u32=386;const LOGO_H:u32=96;
 fn esc(s:&str)->Vec<u8>{winansi_pdf_string(s)}
 fn text(s:&mut Vec<u8>,x:f64,y:f64,z:f64,color:(f64,f64,f64),value:&str){
  s.extend_from_slice(format!("{:.3} {:.3} {:.3} rg BT /F1 {:.1} Tf 1 0 0 1 {:.1} {:.1} Tm (",color.0,color.1,color.2,z,x,y).as_bytes());
  s.extend_from_slice(&esc(value));s.extend_from_slice(b") Tj ET\n");
 }
 fn rect(s:&mut Vec<u8>,x:f64,y:f64,w:f64,h:f64,col:(f64,f64,f64)){
  s.extend_from_slice(format!("{:.3} {:.3} {:.3} rg {:.1} {:.1} {:.1} {:.1} re f\n",col.0,col.1,col.2,x,y,w,h).as_bytes());
 }
 fn clip_text(value:&str,max:usize)->String{let mut s=value.chars().take(max).collect::<String>();if value.chars().count()>max{s.push('…');}s}
 let mut pages:Vec<Vec<u8>>=Vec::new();let mut canvas=Vec::new();let mut y=654.0;let mut rows=0usize;
 let green=(0.035,0.46,0.38);let black=(0.14,0.22,0.25);let grey=(0.37,0.45,0.48);
 fn head(c:&mut Vec<u8>,title:&str,period:&str,green:(f64,f64,f64),black:(f64,f64,f64),grey:(f64,f64,f64)){
  c.extend_from_slice(b"q 151 0 0 37 42 756 cm /Im1 Do Q\n");
  text(c,302.,784.,12.,green,&clip_text(title,38));
  text(c,302.,765.,9.,grey,&clip_text(period,48));
  rect(c,40.,746.,515.,1.6,green);
  rect(c,40.,689.,515.,45.,(0.966,0.973,0.98));
  rect(c,40.,689.,3.5,45.,green);
  text(c,53.,713.,9.,black,"Documento operacional (não é nota fiscal eletrônica)");
  text(c,53.,698.,8.5,grey,"Relatório interno de movimentações, compras, vendas e finanças.");
 }
 head(&mut canvas,title,period,green,black,grey);
 for line in lines {
  let (kind,value)=line.split_once('|').unwrap_or(("@row",line));
  let h=if kind=="@total"{29.0}else if kind=="@heading"{28.0}else if kind=="@note"{26.0}else{21.5};
  if y-h<74.0 {
   pages.push(canvas);canvas=Vec::new();head(&mut canvas,title,period,green,black,grey);y=654.0;rows=0;
  }
  match kind {
   "@heading"=>{rect(&mut canvas,40.,y-7.,515.,23.,(0.86,0.94,0.91));text(&mut canvas,50.,y+1.,10.,green,&clip_text(value,86));},
   "@total"=>{rect(&mut canvas,40.,y-10.,515.,28.,(0.84,0.94,0.90));text(&mut canvas,50.,y+1.,10.,green,&clip_text(value,86));},
   "@note"=>{text(&mut canvas,49.,y+1.,8.,grey,&clip_text(value,103));},
   _=>{if rows%2==0{rect(&mut canvas,40.,y-7.,515.,20.,(0.97,0.98,0.98));}
      // tabular col; values at right (R$) for readability
      let items=value.split(" | ").collect::<Vec<_>>();
      if items.len()>1 {
       let right=items.last().unwrap();let left=items[..items.len()-1].join("  ·  ");
       text(&mut canvas,50.,y+1.,8.8,black,&clip_text(&left,73));
       text(&mut canvas,447.,y+1.,8.8,green,&clip_text(right,21));
      }else{text(&mut canvas,50.,y+1.,8.8,black,&clip_text(value,102));}
      rows+=1;
   }
  }
  y-=h;
 }
 pages.push(canvas);
 let n=pages.len();
 // PDF objects: catalog 1, pages 2, font 3, image 4, then page/content pairs.
 let mut objects:Vec<Vec<u8>>=vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),Vec::new(),b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec()];
 let mut image_object=format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",LOGO_W,LOGO_H,LOGO.len()).into_bytes();
 image_object.extend_from_slice(LOGO);image_object.extend_from_slice(b"\nendstream");objects.push(image_object);
 for (i,mut content) in pages.into_iter().enumerate(){
  rect(&mut content,40.,47.,515.,0.8,(0.86,0.89,0.89));
  text(&mut content,40.,32.,8.,grey,"Recycling System Industrial · Documento operacional (não é NF-e)");
  text(&mut content,505.,32.,8.,grey,&format!("{}/{}",i+1,n));
  let content_id=6+i*2;
  objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> /XObject << /Im1 4 0 R >> >> /Contents {} 0 R >>",content_id).into_bytes());
  let mut stream=format!("<< /Length {} >>\nstream\n",content.len()).into_bytes();stream.extend_from_slice(&content);stream.extend_from_slice(b"\nendstream");objects.push(stream);
 }
 let kids=(0..n).map(|i|format!("{} 0 R",5+i*2)).collect::<Vec<_>>().join(" ");
 objects[1]=format!("<< /Type /Pages /Kids [{}] /Count {} >>",kids,n).into_bytes();
 let mut out=b"%PDF-1.4\n".to_vec();let mut offsets=vec![0];
 for (idx,obj) in objects.iter().enumerate(){offsets.push(out.len());out.extend_from_slice(format!("{} 0 obj\n",idx+1).as_bytes());out.extend_from_slice(obj);out.extend_from_slice(b"\nendobj\n");}
 let xref=out.len();out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n",offsets.len()).as_bytes());
 for off in offsets.iter().skip(1){out.extend_from_slice(format!("{:010} 00000 n \n",off).as_bytes());}
 out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",offsets.len(),xref).as_bytes());
 (out,n)
}
