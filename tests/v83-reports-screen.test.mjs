import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const read=(path)=>readFileSync(new URL('../'+path,import.meta.url),'utf8');
test('Caixas Anteriores botão PDF e atalho F12 contextual',()=>{
 const ui=read('src/renderer/index.tsx');
 assert.match(ui,/ev\.key==='F12'&&isAdmin&&tab==='caixa'&&caixaTab==='previous'/);
 assert.match(ui,/periodPdf\('caixa',periodFrom,periodTo\)/);
 assert.match(ui,/aria-label="Gerar PDF dos caixas do período \(F12\)"/);
 assert.match(ui,/<Printer size=\{18\}\/><FileText size=\{17\}\/>PDF <kbd>F12<\/kbd>/);
});
test('Agrupar financeiro inclui semestre e ano, exporta PDF',()=>{
 const ui=read('src/renderer/index.tsx');
 for(const option of ['<option value="semester">6 meses</option>','<option value="year">Anual</option>'])assert.ok(ui.includes(option));
 assert.match(ui,/periodPdf\('finance',from,to\)/);
 const finance=read('src-tauri/src/finance.rs');
 assert.ok(finance.includes('"semester"'));
 assert.ok(finance.includes('"year"'));
 assert.ok(finance.includes('format!("{}-S{}"'));
});
test('relatórios estilizados em reais, totais e marca',()=>{
 const reports=read('src-tauri/src/reports.rs');
 const pdf=read('src-tauri/src/pdf.rs');
 assert.ok(reports.includes('R$ {},{}'));
 assert.ok(reports.includes('Totais do período'));
 assert.ok(reports.includes('Totais da Gestão Financeira'));
 assert.ok(pdf.includes('make_report_styled'));
 assert.ok(pdf.includes('report-logo.jpg'));
 assert.ok(pdf.includes('Documento operacional (não é nota fiscal eletrônica)'));
});
