//! Relatórios operacionais formatados, não substituem XML NF-e / DANFE.
use rusqlite::{params,Connection};
use serde_json::{json,Value};
use tauri::Manager;
fn er(e:impl std::fmt::Display)->String{e.to_string()}
fn money(v:i64)->String{
 let s=format!("{:.2}",(v as f64/100.0).abs());
 let parts=s.split('.').collect::<Vec<_>>();
 let mut rev=String::new();
 for (i,c) in parts[0].chars().rev().enumerate(){if i>0&&i%3==0{rev.push('.')}rev.push(c)}
 format!("{}R$ {},{}",if v<0{"- "}else{""},rev.chars().rev().collect::<String>(),parts[1])
}
fn get_date(v:&Value,key:&str)->Result<String,String>{let s=v.get(key).and_then(Value::as_str).ok_or("DATA_OBRIGATORIA")?;
 chrono::NaiveDate::parse_from_str(s,"%Y-%m-%d").map_err(|_|"DATA_INVALIDA".to_string())?;Ok(s.into())}
fn sum(db:&Connection,sql:&str,from:&str,to:&str)->Result<i64,String>{db.query_row(sql,params![from,to],|r|r.get(0)).map_err(er)}
fn build_cash(db:&Connection,from:&str,to:&str)->Result<Vec<String>,String>{
 let mut lines=vec!["@heading|Caixas anteriores · Movimentações do período".into(),
 "@note|Número · Abertura · Fechamento · Saldo final (R$)".into()];
 let sql=r#"SELECT c.id,substr(c.opened_at,1,16),coalesce(substr(c.closed_at,1,16),'Em aberto'),c.initial_balance_cents,
 COALESCE((SELECT SUM(CASE WHEN s.kind='sale' THEN p.amount_cents ELSE 0 END) FROM payments p JOIN sales s ON s.id=p.sale_id WHERE p.caixa_id=c.id AND p.method='cash'),0),
 COALESCE((SELECT SUM(CASE WHEN s.kind='purchase' THEN p.amount_cents ELSE 0 END) FROM payments p JOIN sales s ON s.id=p.sale_id WHERE p.caixa_id=c.id AND p.method='cash'),0),
 COALESCE((SELECT SUM(m.amount_cents) FROM caixa_movements m WHERE m.caixa_id=c.id AND m.kind='deposit'),0),
 COALESCE((SELECT SUM(m.amount_cents) FROM caixa_movements m WHERE m.caixa_id=c.id AND m.kind='withdrawal'),0)
 FROM caixa_sessions c WHERE substr(c.opened_at,1,10) BETWEEN ?1 AND ?2 ORDER BY c.id"#;
 let mut st=db.prepare(sql).map_err(er)?;
 let rows=st.query_map(params![from,to],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?,r.get::<_,i64>(5)?,r.get::<_,i64>(6)?,r.get::<_,i64>(7)?))).map_err(er)?;
 let (mut initial,mut sales_cash,mut purchases_cash,mut deposits,mut withdrawals,mut count)=(0,0,0,0,0,0);
 for row in rows{let (id,opened,closed,ini,received,paid,dep,withdraw)=row.map_err(er)?;
  initial+=ini;sales_cash+=received;purchases_cash+=paid;deposits+=dep;withdrawals+=withdraw;count+=1;
  lines.push(format!("@row|Caixa #{id} · {opened} · {closed} | {}",money(ini+received-paid+dep-withdraw)));
 }
 if count==0{lines.push("@note|Nenhum caixa encontrado no intervalo.".into())}
 let sale_total=sum(db,"SELECT COALESCE(SUM(s.total_cents),0) FROM sales s JOIN caixa_sessions c ON c.id=s.caixa_id WHERE s.kind='sale' AND substr(c.opened_at,1,10) BETWEEN ?1 AND ?2",from,to)?;
 let purchase_total=sum(db,"SELECT COALESCE(SUM(s.total_cents),0) FROM sales s JOIN caixa_sessions c ON c.id=s.caixa_id WHERE s.kind='purchase' AND substr(c.opened_at,1,10) BETWEEN ?1 AND ?2",from,to)?;
 lines.push("@heading|Detalhamento · Compras e vendas por caixa".into());
 let mut detail=db.prepare("SELECT s.caixa_id,s.invoice_number,s.kind,s.total_cents FROM sales s JOIN caixa_sessions c ON c.id=s.caixa_id WHERE substr(c.opened_at,1,10) BETWEEN ?1 AND ?2 ORDER BY s.caixa_id,s.id").map_err(er)?;
 let ds=detail.query_map(params![from,to],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?))).map_err(er)?;
 for r in ds{let (caixa,invoice,kind,amount)=r.map_err(er)?;lines.push(format!("@row|Caixa #{caixa} · {} · {} | {}",if kind=="sale"{"Venda"}else{"Compra"},invoice.unwrap_or_default(),money(amount)));}
 lines.push("@heading|Totais do período".into());
 for (label,value) in [("Quantidade de caixas",count.to_string()),("Saldo inicial somado",money(initial)),("Vendas totais",money(sale_total)),("Compras totais",money(purchase_total)),("Vendas em dinheiro",money(sales_cash)),("Compras em dinheiro",money(purchases_cash)),("Suprimentos",money(deposits)),("Sangrias",money(withdrawals)),("Saldo final em dinheiro somado",money(initial+sales_cash-purchases_cash+deposits-withdrawals))]{lines.push(format!("@total|{label}: {value}"));}
 Ok(lines)
}
fn bucket(date:&str,mode:&str)->String{
 let yyyy=date.get(..4).unwrap_or(date);let month=date.get(5..7).unwrap_or("01").parse::<u32>().unwrap_or(1);
 match mode {
 "year"=>yyyy.into(),"semester"=>format!("{}-S{}",yyyy,if month<=6{1}else{2}),
 "month"=>date.get(..7).unwrap_or(date).into(),
 "week"=>chrono::NaiveDate::parse_from_str(date.get(..10).unwrap_or(date),"%Y-%m-%d").map(|d|d.format("%G-W%V").to_string()).unwrap_or_default(),
 _=>date.get(..10).unwrap_or(date).into() }
}
fn build_finance(db:&Connection,from:&str,to:&str,mode:&str)->Result<Vec<String>,String>{
 if !["day","week","month","semester","year"].contains(&mode){return Err("AGRUPAMENTO_INVALIDO".into())}
 let mut by=std::collections::BTreeMap::<String,(i64,i64,i64,i64)>::new();
 let mut sales=db.prepare("SELECT substr(s.created_at,1,10),l.total_cents,l.weight_grams,l.cost_per_kg FROM sales s JOIN sale_lines l ON l.sale_id=s.id WHERE s.kind='sale' AND substr(s.created_at,1,10) BETWEEN ?1 AND ?2 ORDER BY s.created_at").map_err(er)?;
 let rows=sales.query_map(params![from,to],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,Option<i64>>(3)?))).map_err(er)?;
 for r in rows{let (date,revenue,grams,cost)=r.map_err(er)?;let e=by.entry(bucket(&date,mode)).or_default();e.0+=revenue;if let Some(c)=cost{e.1+=(grams*c+500)/1000}else{e.3+=1;}}
 let mut expense=db.prepare("SELECT occurred_at,amount_cents FROM expenses WHERE occurred_at BETWEEN ?1 AND ?2").map_err(er)?;
 let rows=expense.query_map(params![from,to],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?))).map_err(er)?;
 for r in rows{let (date,amount)=r.map_err(er)?;by.entry(bucket(&date,mode)).or_default().2+=amount;}
 let mut lines=vec![format!("@heading|Gestão Financeira · Agrupar: {}",match mode{"day"=>"Dia","week"=>"Semana","month"=>"Mês","semester"=>"6 meses",_=>"Anual"}),
 "@note|Período · Receitas · CMV · Despesas · Resultado (R$)".into()];
 let (mut revenue,mut costs,mut expenses,mut missing)=(0,0,0,0);
 for (period,(r,c,e,u)) in &by{
  revenue+=r;costs+=c;expenses+=e;missing+=u;
  lines.push(format!("@row|{} · Receitas {} · CMV {} · Despesas {} | {}",period,money(*r),money(*c),money(*e),if *u>0{"Custo incompleto".to_string()}else{money(r-c-e)}));
 }
 if by.is_empty(){lines.push("@note|Nenhum registro encontrado no período.".into())}
 lines.push("@heading|Rentabilidade por produto".into());
 let mut items=db.prepare("SELECT a.designation,SUM(l.total_cents),SUM(CASE WHEN l.cost_per_kg IS NULL THEN 0 ELSE (l.weight_grams*l.cost_per_kg+500)/1000 END),SUM(CASE WHEN l.cost_per_kg IS NULL THEN 1 ELSE 0 END) FROM sale_lines l JOIN sales s ON s.id=l.sale_id JOIN articles a ON a.id=l.article_id WHERE s.kind='sale' AND substr(s.created_at,1,10) BETWEEN ?1 AND ?2 GROUP BY a.id,a.designation ORDER BY SUM(l.total_cents) DESC").map_err(er)?;
 let rows=items.query_map(params![from,to],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?))).map_err(er)?;
 for r in rows{let (name,r,c,u)=r.map_err(er)?;lines.push(format!("@row|{} · Vendas {} · CMV {} | {}",name,money(r),money(c),if u>0{"Custo incompleto".into()}else{money(r-c)}));}
 lines.push("@heading|Totais da Gestão Financeira".into());
 for (label,value) in [("Faturamento",money(revenue)),("CMV conhecido",money(costs)),("Lucro bruto estimado",if missing>0{"Indisponível (custos incompletos)".into()}else{money(revenue-costs)}),("Despesas",money(expenses)),("Resultado líquido estimado",if missing>0{"Indisponível (custos incompletos)".into()}else{money(revenue-costs-expenses)}),("Linhas com custo desconhecido",missing.to_string())]{lines.push(format!("@total|{label}: {value}"));}
 Ok(lines)
}
fn legacy_lines(db:&Connection,kind:&str,from:&str,to:&str)->Result<Vec<String>,String>{
 let mut lines=vec![format!("@heading|Relatório de {}",kind),"@note|Valores monetários expressos em R$.".into()];
 let condition=match kind{"compras"=>" AND kind='purchase'","vendas"=>" AND kind='sale'",_=>""};
 if ["compras","vendas","consolidado"].contains(&kind){
  let sql=format!("SELECT id,kind,substr(created_at,1,16),total_cents FROM sales WHERE substr(created_at,1,10) BETWEEN ?1 AND ?2 {} ORDER BY id",condition);
  let mut st=db.prepare(&sql).map_err(er)?;
  let rows=st.query_map(params![from,to],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?))).map_err(er)?;
  let(mut purchases,mut sales)=(0,0);
  for r in rows{let(id,k,dt,amount)=r.map_err(er)?;if k=="sale"{sales+=amount}else{purchases+=amount};lines.push(format!("@row|#{id} · {} · {dt} | {}",if k=="sale"{"Venda"}else{"Compra"},money(amount)));}
  lines.push(format!("@total|Total de vendas: {}",money(sales)));lines.push(format!("@total|Total de compras: {}",money(purchases)));
 }
 if ["fiscal","consolidado"].contains(&kind){
  lines.push("@heading|Documentos fiscais · Controle interno".into());
  let mut st=db.prepare("SELECT id,status,substr(created_at,1,10) FROM fiscal_documents WHERE substr(created_at,1,10) BETWEEN ?1 AND ?2 ORDER BY id").map_err(er)?;
  let rows=st.query_map(params![from,to],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).map_err(er)?;
  for row in rows{let(id,status,date)=row.map_err(er)?;lines.push(format!("@row|Documento {id} · {date} · {status}"))}
  lines.push("@note|Não comprova autorização SEFAZ. Não substitui XML autorizado.".into());
 }
 Ok(lines)
}
pub fn dispatch(db:&Connection,app:&tauri::AppHandle,channel:&str,v:&Value)->Result<Value,String>{
 if channel!="reports:generate"{return Err("CANAL_RELATORIO_INVALIDO".into())}
 let kind=v.get("kind").and_then(Value::as_str).ok_or("TIPO_RELATORIO_INVALIDO")?;
 let from=get_date(v,"from")?;let to=get_date(v,"to")?;if from>to{return Err("PERIODO_INVALIDO".into())}
 let lines=match kind{"caixa"=>build_cash(db,&from,&to)?,"finance"=>build_finance(db,&from,&to,v.get("groupBy").and_then(Value::as_str).unwrap_or("month"))?,"compras"|"vendas"|"fiscal"|"consolidado"=>legacy_lines(db,kind,&from,&to)?,_=>return Err("TIPO_RELATORIO_INVALIDO".into())};
 save(app,kind,&from,&to,&lines)
}
fn save(app:&tauri::AppHandle,kind:&str,from:&str,to:&str,lines:&[String])->Result<Value,String>{
 let folder=app.path().document_dir().map_err(er)?.join("Recycling System").join("Relatorios");
 std::fs::create_dir_all(&folder).map_err(er)?;
 let path=folder.join(format!("Relatorio-{}-{}-{}.pdf",kind,from,to));
 let(title,pages)=(format!("Relatório {}",match kind{"caixa"=>"Caixas Anteriores","finance"=>"Gestão Financeira","compras"=>"Compras","vendas"=>"Vendas","fiscal"=>"Notas Fiscais",_=>"Consolidado"}),format!("{} a {}",from,to));
 let(bytes,n)=crate::pdf::make_report_styled(&title,&pages,lines);
 std::fs::write(&path,bytes).map_err(er)?;
 opener::open(&path).map_err(|e|format!("PDF_SALVO_MAS_NAO_ABERTO: {e}"))?;
 Ok(json!({"path":path.to_string_lossy(),"pages":n,"fiscal_official":false}))
}
pub fn automatic_close(db:&Connection,app:&tauri::AppHandle,caixa_id:i64)->Result<Value,String>{
 let (start,end):(String,String)=db.query_row("SELECT substr(opened_at,1,10),substr(coalesce(closed_at,opened_at),1,10) FROM caixa_sessions WHERE id=?1",[caixa_id],|r|Ok((r.get(0)?,r.get(1)?))).map_err(er)?;
 let (initial,sale_total,purchase_total,deposits,withdrawals,cash_sale,cash_purchase):(i64,i64,i64,i64,i64,i64,i64)=db.query_row(r#"SELECT c.initial_balance_cents,
 COALESCE((SELECT SUM(total_cents) FROM sales WHERE caixa_id=c.id AND kind='sale'),0),
 COALESCE((SELECT SUM(total_cents) FROM sales WHERE caixa_id=c.id AND kind='purchase'),0),
 COALESCE((SELECT SUM(amount_cents) FROM caixa_movements WHERE caixa_id=c.id AND kind='deposit'),0),
 COALESCE((SELECT SUM(amount_cents) FROM caixa_movements WHERE caixa_id=c.id AND kind='withdrawal'),0),
 COALESCE((SELECT SUM(p.amount_cents) FROM payments p JOIN sales s ON s.id=p.sale_id WHERE p.caixa_id=c.id AND p.method='cash' AND s.kind='sale'),0),
 COALESCE((SELECT SUM(p.amount_cents) FROM payments p JOIN sales s ON s.id=p.sale_id WHERE p.caixa_id=c.id AND p.method='cash' AND s.kind='purchase'),0)
 FROM caixa_sessions c WHERE c.id=?1"#,[caixa_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).map_err(er)?;
 let mut lines=vec![format!("@heading|Fechamento automático do Caixa #{}",caixa_id),format!("@note|Aberto em {} · Fechado em {}",start,end),"@heading|Compras e vendas desta sessão".into()];
 let mut details=db.prepare("SELECT id,kind,coalesce(invoice_number,''),total_cents FROM sales WHERE caixa_id=?1 ORDER BY id").map_err(er)?;
 let rows=details.query_map([caixa_id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?))).map_err(er)?;
 for r in rows{let(id,kind,invoice,amount)=r.map_err(er)?;lines.push(format!("@row|#{id} · {} · {} | {}",if kind=="sale"{"Venda"}else{"Compra"},invoice,money(amount)));}
 lines.push("@heading|Totais do fechamento".into());
 for (label,value) in [("Saldo inicial",initial),("Total de vendas",sale_total),("Total de compras",purchase_total),("Vendas em dinheiro",cash_sale),("Compras em dinheiro",cash_purchase),("Suprimentos",deposits),("Sangrias",withdrawals),("Saldo final em dinheiro",initial+cash_sale-cash_purchase+deposits-withdrawals)]{lines.push(format!("@total|{}: {}",label,money(value)));}
 save(app,&format!("fechamento-caixa-{caixa_id}"),&start,&end,&lines)
}
#[cfg(test)] mod tests{use super::*;#[test] fn test_reais(){assert_eq!(money(16800),"R$ 168,00");assert_eq!(money(122550),"R$ 1.225,50");assert_eq!(money(-123),"- R$ 1,23");}#[test] fn test_semesters(){assert_eq!(bucket("2026-06-30","semester"),"2026-S1");assert_eq!(bucket("2026-07-01","semester"),"2026-S2");assert_eq!(bucket("2026-12-31","year"),"2026");}}
