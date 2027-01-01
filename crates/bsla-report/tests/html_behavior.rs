#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! DOM regressions run explicitly with Node.js and an external jsdom installation.

#[path = "html_support/dom.rs"]
mod dom;
#[path = "../examples/sample_report.rs"]
#[allow(dead_code)]
mod samples;

use std::io::Write;
use std::process::{Command, Stdio};

#[test]
#[ignore = "Requires BSLA_HTML_NODE and BSLA_HTML_JSDOM outside the product dependencies"]
fn browser_behavior_regressions() {
    // Missing browser dependencies skip local runs and fail CI.
    let Some(node) = dom::node_with_jsdom("browser_behavior_regressions") else {
        return;
    };
    let script_override =
        std::env::var_os("BSLA_HTML_SCRIPT").map(|path| bsla_core::fs::read_text(path).unwrap());
    let style_override =
        std::env::var_os("BSLA_HTML_STYLE").map(|path| bsla_core::fs::read_text(path).unwrap());
    let pages: std::collections::BTreeMap<_, _> = [
        ("diff", samples::diff_report()),
        ("diff-plain", samples::plain_diff_report()),
        ("project", samples::project_report()),
        ("query", samples::query_report()),
    ]
    .into_iter()
    .map(|(mode, report)| {
        let html = bsla_report::render_html(&report);
        let html = script_override.as_ref().map_or_else(
            || html.clone(),
            |script| html.replace(include_str!("../assets/map.js"), script),
        );
        let html = style_override.as_ref().map_or_else(
            || html.clone(),
            |style| html.replace(include_str!("../assets/map.css"), style),
        );
        (mode, html)
    })
    .collect();
    let mut child = Command::new(node)
        .args([
            "-e",
            &DOM_TESTS.replace("/*DATA_SCRIPT*/", include_str!("../assets/data.js")),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&pages).unwrap())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    println!("{}", String::from_utf8_lossy(&result.stdout));
}

const DOM_TESTS: &str = r#"
const fs = require('node:fs');
const assert = require('node:assert/strict');
const {JSDOM, VirtualConsole} = require(process.env.BSLA_HTML_JSDOM);
const pages = JSON.parse(fs.readFileSync(0,'utf8'));
/*DATA_SCRIPT*/
const failures = [];
let passed = 0;
function open(mode, mutate = () => {}, width = 1290) {
  const html = pages[mode].replace('const R = unpackPage(JSON.parse(document.getElementById("report").textContent));',
    'const R = unpackPage(JSON.parse(document.getElementById("report").textContent)); window.__mutate(R);');
  const errors = [];
  const vc = new VirtualConsole(); vc.on('jsdomError',e => errors.push(e.message));
  const dom = new JSDOM(html,{runScripts:'dangerously',pretendToBeVisual:true,virtualConsole:vc,
    url:'file:///offline/'+mode+'.html',beforeParse(w){
      w.__mutate=mutate;w.__scrolled=[];w.HTMLElement.prototype.scrollIntoView = function(){w.__scrolled.push(this);};w.requestAnimationFrame=fn=>fn();
      w.__matrixWidth=width;
      w.HTMLElement.prototype.getBoundingClientRect=function(){return {width:this.classList.contains('matrix-pair') ? w.__matrixWidth : this.parentElement?.classList.contains('matrix-name-measure') ? this.textContent.length*7 : 0};};
    }});
  assert.deepEqual(errors,[]);
  return {dom,d:dom.window.document,w:dom.window,errors};
}
function test(label, run) {
  try {run(); passed++; console.log('OK '+label);} catch(e) {failures.push(label+': '+e.stack);}
}
function expand(n,w) {assert.ok(n); n.open=true; n.dispatchEvent(new w.Event('toggle'));}
function detail(d,text) {return [...d.querySelectorAll('details')].find(n => n.firstElementChild.textContent.startsWith(text));}
function boxes(d,key) {return [...d.querySelectorAll('.compare .mbox')].filter(n => n.dataset.module === key);}
function brick(box,method) {return [...box.querySelectorAll('.brick')].find(b => b.getAttribute('aria-label').startsWith(method+','));}

test('Test Incoming coupling comes from metrics including zero',() => {
  const {dom,d,w} = open('diff',r => {
    const s=r.head_metrics.modules.find(s=>s.module.endsWith('ЗаплатыПакеты'));
    s.ca_test_files=7;s.ca_test_sites=13;
  });
  d.querySelector('input[aria-label="Separate test calls"]').click();
  const table=d.querySelectorAll('.matrix')[1];
  for (const [module,files,sites] of [['ПадьЛуг_ЗаплатыОтбор','0','0'],['ПадьЛуг_ЗаплатыПакеты','7','13']]) {
    const col=[...table.querySelectorAll('thead tr:first-child th')].findIndex(n=>n.textContent===module);
    assert.ok(col>0);
    const rows=table.querySelectorAll('thead tr');
    assert.equal(rows[2].firstElementChild.textContent,'Incoming coupling (test files)');
    assert.equal(rows[2].children[col].textContent,files);
    assert.equal(rows[3].firstElementChild.textContent,'Incoming coupling (test sites)');
    assert.equal(rows[3].children[col].textContent,sites);
  }
  dom.window.close();
});

test('Donor topics have local numbers independent of part components',() => {
  for(const source of ['lcom4','settings']) {
    const {dom,d}=open('diff',r=>{
      const stats=r.head_metrics.modules.find(s=>s.module.endsWith('ЗаплатыПакеты'));
      stats.topic_source=source;
      stats.topics=[{name:'Topic 0',source,methods:['ПолучитьПакет']},{name:'Topic 1',source,methods:['Служебная']}];
    });
    const before=boxes(d,'ERP:CommonModule.ПадьЛуг_Заплаты')[0],after=boxes(d,'ERP:CommonModule.ПадьЛуг_ЗаплатыПакеты')[0];
    assert.equal(brick(before,'ПолучитьПакет').textContent,brick(before,'Служебная').textContent);
    assert.notEqual(brick(after,'ПолучитьПакет').textContent,brick(after,'Служебная').textContent);
    assert.equal(before.querySelectorAll('.swatch').length,2);
    assert.deepEqual([...new Set([...before.querySelectorAll('.brick')].map(n=>n.textContent))],['1','2']);
    if(source==='lcom4') {
      assert.equal(after.querySelectorAll('.brick.m0').length,2);
      assert.equal(after.querySelectorAll('.lcom-group').length,2);
      assert.equal(brick(before,'ПолучитьПакет').classList.contains('m0'),false);
    }
    dom.window.close();
  }
});

test('Limit columns for a node with 1499 incoming and outgoing links',()=>{
  const {dom,d}=open('project',r=>{
    const [hub,...others]=r.head.modules;
    const e=r.head.edges[0];
    const make=(from,to,i)=>({...e,file:from.path,line:i+3,from_module:from.key,to:{internal:{module:to.key,method:'ПолучитьПакет'}}});
    const star=others.flatMap((m,i)=>[make(hub,m,i),make(m,hub,i)]);
    r.head.edges=[...star,...r.head.edges.slice(0,15000-star.length)];
  });
  const r=unpackPage(JSON.parse(d.getElementById('report').textContent));
  const ordered=[...r.head.modules].sort((a,b)=>a.key<b.key?-1:1);
  const search=d.querySelector('#module-search');search.value=r.head.modules[0].label;
  search.dispatchEvent(new dom.window.Event('input'));
  const start=performance.now();
  [...d.querySelectorAll('.project-table .link')].find(n=>n.textContent===r.head.modules[0].label).click();
  const elapsed=performance.now()-start;
  const matrix=d.querySelector('.card .matrix');
  assert.ok(matrix.querySelectorAll('thead tr:first-child .module').length<=24);
  assert.ok(d.querySelectorAll('.card .matrix td').length<=1700);
  assert.equal(matrix.querySelector('thead tr:first-child .module').textContent,ordered[0].label);
  const next=[...d.querySelectorAll('.card button')].find(n=>n.textContent==='Next modules');
  assert.ok(next);next.click();
  assert.equal(d.querySelector('.card .matrix thead tr:first-child .module').textContent,ordered[24].label);
  assert.ok(d.querySelectorAll('.card .matrix td').length<=1700);
  console.log('Card: '+Math.round(elapsed)+' ms jsdom, '+d.querySelectorAll('.card .matrix td').length+' td');
  dom.window.close();
});

function queryFixture(r,direction) {
  const [a,b,c]=r.head.modules.filter(m=>m.role==='production');
  const node=(m,depth)=>({module:m.key,method:'Пуск',depth});
  const edge=(from,to,i)=>({...r.head.edges[0],from_module:from.key,from_method:'Пуск',file:from.path,line:i,to:{internal:{module:to.key,method:'Пуск'}}});
  r.query={...r.query,masks:['*'],direction,depth:2,roots:[node(a,0)],nodes:[node(a,0),node(b,1),node(c,1)],sites:[edge(a,b,10),edge(b,a,20)]};
  return {a,b,c,node,edge};
}
test('Mark a back edge as repeated at the current path depth',()=>{
  const {dom,d,w}=open('query',r=>queryFixture(r,'callees'));
  const root=d.querySelector('.query-tree details');expand(root,w);
  const child=root.querySelector('details');expand(child,w);
  const repeat=[...child.querySelectorAll('li')].find(n=>n.textContent.includes('repeated on path'));
  assert.ok(repeat);assert.ok(repeat.textContent.includes('depth 2'));
  assert.equal(repeat.querySelectorAll('details').length,0);
  dom.window.close();
});
test('Label both directions relative to the current method',()=>{
  const {dom,d,w}=open('query',r=>{
    const {a,b,c,node,edge}=queryFixture(r,'both');
    r.query.sites=[edge(b,a,10),edge(a,c,20)];
  });
  const root=d.querySelector('.query-tree details');expand(root,w);
  const labels=[...root.querySelectorAll('summary')].slice(1).map(n=>n.textContent);
  assert.equal(labels.filter(s=>s.includes(' called by ')).length,1);
  assert.equal(labels.filter(s=>s.includes(' calls ')).length,1);
  dom.window.close();
});

test('Match same-name targets in two projects by donor',()=>{
  const {dom,d}=open('diff',r=>{
    const donor=r.base.modules.find(m=>m.name==='ПадьЛуг_Заплаты');
    const destination=r.head.modules.find(m=>m.name==='ПадьЛуг_ЗаплатыПакеты');
    const donorStats=r.base_metrics.modules.find(s=>s.module===donor.key);
    const destStats=r.head_metrics.modules.find(s=>s.module===destination.key);
    destStats.topics.forEach(t=>t.source='split');destStats.topic_source='split';
    destination.name=destination.label='Пакеты'; donorStats.topics[0].name='Пакеты';
    const donor2={...donor,key:'УТ:CommonModule.Донор',name:'Донор',label:'Донор',project:'УТ'};
    const dest2={...destination,key:'УТ:CommonModule.Пакеты',project:'УТ'};
    r.base.modules.push(donor2);r.head.modules.push(dest2);
    r.base_metrics.modules.push({...donorStats,module:donor2.key});
    r.head_metrics.modules.push({...destStats,module:dest2.key});
    r.diff.modules_split.push({from:donor2.key,into:[dest2.key],methods:2});
    r.diff.methods_moved.push(...r.diff.methods_moved.filter(m=>m.to===destination.key).map(m=>({...m,from:donor2.key,to:dest2.key})));
  });
  const donor=boxes(d,'ERP:CommonModule.ПадьЛуг_Заплаты')[0], donor2=boxes(d,'УТ:CommonModule.Донор')[0];
  const dest=boxes(d,'ERP:CommonModule.ПадьЛуг_ЗаплатыПакеты')[0], dest2=boxes(d,'УТ:CommonModule.Пакеты')[0];
  const key=n=>brick(n,'ПолучитьПакет').dataset.topic;
  assert.equal(key(donor),key(dest));assert.equal(key(donor2),key(dest2));assert.notEqual(key(donor),key(donor2));
  dom.window.close();
});

test('Show callers before and after exported method moves',()=>{
  const {dom,d,w}=open('diff');
  const change=detail(d,'Exported interface changes');expand(change,w);
  assert.equal(change.querySelectorAll('li').length,2);
  for (const line of [514,520]) {
    const row=[...change.querySelectorAll('li')].find(n=>n.textContent.includes(':'+line));
    assert.ok(row); assert.ok(row.textContent.includes('moved'));
    assert.ok(row.textContent.includes('BEFORE:'));assert.ok(row.textContent.includes('AFTER:'));
    assert.equal(row.textContent.split(':'+line).length-1,2);
    assert.ok(row.textContent.startsWith('ПадьЛуг_Заплаты.'));
  }
  dom.window.close();
});

test('External targets show kind, source and base name',()=>{
  const {dom,d,w}=open('diff',r=>{
    const e={...r.head.edges[0],kind:'by_name',source:'own',to:{external:{module:'ОбщегоНазначения',method:'Проверить'}}};
    r.labels.external["ОбщегоНазначения"]="ОбщегоНазначения";
    r.head.edges.push(e);
    r.head.provenance.external.push(e);r.head.provenance.external_total++;
  });
  const removed=detail(d,'Removed sites');expand(removed,w);
  assert.ok(removed.textContent.includes('→ ПадьЛуг_Заплаты.'));
  assert.ok(removed.textContent.includes('[call; both sources]'));
  assert.equal(removed.textContent.includes('ERP:CommonModule.'),false);
  const external=[...d.querySelectorAll('details')].filter(n=>n.firstElementChild.textContent.startsWith('External dependencies · sites')).at(-1);expand(external,w);
  assert.ok(external.textContent.includes('external target: ОбщегоНазначения.Проверить [reference by name; built-in parser]'));
  dom.window.close();
});

test('Sort text columns by displayed label then key',()=>{
  const {dom,d}=open('project',r=>{
    r.head.modules=r.head.modules.slice(0,3);
    r.head.modules.forEach((m,i)=>m.name=m.label='Модуль000'+(i+1));
    r.head.modules[0].kind='form_module';r.head.modules[1].kind='manager_module';r.head.modules[2].kind='manager_module';
    r.head.modules[0].belonging='own';r.head.modules[1].belonging='adopted';r.head.modules[2].belonging='adopted';
  });
  const sort=d.querySelectorAll('.sort')[2]; sort.click();
  const labels=()=>[...d.querySelectorAll('.project-table tbody tr')].map(n=>n.children[2].textContent);
  assert.deepEqual(labels(),['Form','Manager','Manager']);sort.click();
  assert.deepEqual(labels(),['Manager','Manager','Form']);
  assert.deepEqual([...d.querySelectorAll('.project-table .link')].slice(0,2).map(n=>n.textContent),['Модуль0002','Модуль0003']);
  d.querySelectorAll('.sort')[3].click();
  assert.deepEqual([...d.querySelectorAll('.project-table tbody tr')].map(n=>n.children[3].textContent),['Adopted','Adopted','Own']);
  dom.window.close();
});
test('Configured Outgoing coupling thresholds and shared filter legends',()=>{
  for (const mode of ['diff','project']) {
    const {dom,d}=open(mode,r=>{
      r.settings.effective.thresholds.ce=5;r.settings.effective.thresholds_test.ce=1;
      r.head.modules.slice(0,4).forEach((m,i)=>{
        m.name=m.label='А'+i;m.role='production';r.head_metrics.modules.find(s=>s.module===m.key).ce=[0,2,5,6][i];
      });
    });
    const legend=d.querySelector('.key .ce-legend');
    assert.equal(legend.querySelectorAll('.tl').length,6);
    for (const text of ['good: up to 2','borderline: 3..5','poor: above 5','Thresholds come from the active report settings','good: up to 0','borderline: 1..1']) assert.ok(legend.textContent.includes(text));
    if (mode==='project') {
      assert.equal(d.querySelectorAll('.ce-legend').length,2);
      assert.equal(d.querySelectorAll('.ce-legend')[1].textContent,legend.textContent);
      assert.deepEqual([...d.querySelectorAll('.project-table tbody tr')].slice(0,4).map(n=>n.children[7].firstChild.className),['tl ok','tl ok','tl mid','tl bad']);
    }
    dom.window.close();
  }
  const {dom,d}=open('project',r=>{r.settings.effective.thresholds.ce=0;r.settings.effective.thresholds_test.ce=0;});
  assert.equal(d.querySelectorAll('.ce-legend .tl').length,0);
  assert.ok(d.querySelector('.ce-legend').textContent.includes('Threshold disabled'));
  dom.window.close();
});

test('Align donor and parts with short topics and full tooltip labels',()=>{
  const {dom,d,w}=open('diff');
  const split=d.querySelector('.coh.split-frame');
  assert.equal(split.querySelector('.before-box .mbox').dataset.module,'ERP:CommonModule.ПадьЛуг_Заплаты');
  assert.deepEqual([...split.querySelectorAll('.after-grid .mbox')].map(n=>n.dataset.module),['ERP:CommonModule.ПадьЛуг_ЗаплатыПакеты','ERP:CommonModule.ПадьЛуг_ЗаплатыОтбор']);
  assert.equal(split.querySelector('.arrow').textContent,'→');
  assert.equal(split.querySelector('.side-title').textContent,'One module → 2');
  const swatch=split.querySelector('.before-box .swatch');
  assert.equal(swatch.textContent.includes('ERP:'),false);
  assert.ok(swatch.textContent.endsWith('Пакеты (2 methods)'));
  swatch.dispatchEvent(new w.MouseEvent('pointerover',{bubbles:true,clientX:20,clientY:20}));
  assert.equal(d.getElementById('tip').textContent,'ПадьЛуг_ЗаплатыПакеты');
  const method=split.querySelector('.before-box .brick');
  method.dispatchEvent(new w.MouseEvent('pointerover',{bubbles:true,clientX:20,clientY:20}));
  assert.ok(d.getElementById('tip').textContent.startsWith('ПадьЛуг_Заплаты.ПолучитьПакет'));
  for (const n of d.querySelectorAll('[data-topic]')) assert.equal(n.classList.contains('dim'),n.dataset.topic!==method.dataset.topic);
  assert.deepEqual([...split.querySelectorAll('.after-grid .mbox')].map(n=>n.querySelectorAll('.swatch').length),[1,1]);
  const others=detail(d,'Other changed modules');
  assert.equal(others.open,false);expand(others,w);
  assert.equal(others.querySelectorAll('.other-modules tbody tr').length,1);
  assert.equal(boxes(d,'ERP:CommonModule.ПадьЛуг_Заказы').length,0);
  dom.window.close();
});

test('Rotated headers, header metrics and labeled totals',()=>{
  const {dom,d}=open('diff');
  const table=d.querySelector('.matrix');
  assert.equal(table.querySelectorAll('thead .rot').length,2);
  assert.deepEqual([...table.querySelectorAll('.metric-total')].map(n=>n.textContent),['0','1','2']);
  assert.equal(table.querySelector('thead tr:last-child').textContent,'Call sites by file');
  assert.equal(table.querySelector('tbody').textContent.includes('Incoming coupling (files)'),false);
  assert.equal(table.querySelector('tfoot tr').lastChild.textContent,'2');
  assert.ok(table.querySelector('.metric-total').title.includes('Sum'));
  dom.window.close();
});

test('Count extra topics from annotations and CallerUsage only',()=>{
  for (const source of ['split','settings','lcom4']) {
    const {dom,d}=open('diff',r=>{
      const s=r.base_metrics.modules.find(s=>s.module.endsWith('ПадьЛуг_Заплаты'));
      s.topic_source=source;
      s.topics.forEach(t=>t.source=source);
      s.topics.push({name:'Internal only',source,methods:['Служебная']});
      r.base.edges=r.base.edges.filter(e=>e.to.internal?.method!=='ДобавитьОтбор');
      s.ca_sites=1;s.callers[0].sites=1;s.callers[0].methods_used=['ПолучитьПакет'];
      s.callers[0].topics_used=s.callers[0].topics_used.slice(0,1);
    });
    d.getElementById('all-changed').click();
    const table=d.querySelector('.matrix');
    assert.equal(table.querySelectorAll('tbody .topic-hatch').length,source==='lcom4'?0:1);
    assert.equal(table.querySelector('tbody .extra-topics')?.textContent,source==='lcom4'?undefined:'1 extra topic');
    assert.equal(d.querySelectorAll('.matrix')[1].querySelectorAll('tbody .topic-hatch').length,0);
    dom.window.close();
  }
  const {dom,d}=open('diff');
  assert.equal(d.querySelector('.matrix tbody .topic-hatch'),null);
  d.querySelector('input[aria-label="Separate test calls"]').click();
  assert.equal(d.querySelector('.matrix tbody .extra-topics').textContent,'1 extra topic');
  dom.window.close();
});

test('Metric pairs, verdict and expanded nonempty lists',()=>{
  const {dom,d}=open('diff',r=>{
    r.findings.push({...r.findings[0],level:'block',message:'Blocking finding'});
    r.diff.cycles_added=[{modules:r.head.modules.slice(0,2).map(m=>m.key),edges:[]}];
  });
  assert.deepEqual([...d.querySelectorAll('.score .was')].map(n=>n.textContent),['2','0','1','2']);
  assert.deepEqual([...d.querySelectorAll('.score .now')].map(n=>n.textContent),['1','0','1','2']);
  assert.equal(d.querySelectorAll('.score .arr').length,4);
  assert.equal(d.querySelector('.diff-verdict').textContent,'Module ПадьЛуг_Заплаты: 1295 lines, 2 topics, called by 1 file (2 sites) → 2 modules, one topic each');
  for (const title of ['Split modules','Moved methods','New edges','Removed edges','New cycles','Blocking','Warnings']) assert.equal(detail(d,title).open,true,title);
  assert.equal(detail(d,'Renamed modules'),undefined);
  assert.equal([...d.querySelectorAll('details>summary')].filter(n=>n.textContent.endsWith(' · 0')).length,0);
  dom.window.close();
});

test('Pinned tooltips follow the cell on scroll and close on Escape',()=>{
  const {dom,d,w}=open('diff');
  const cell=d.querySelector('.matrix tbody .cell'), tip=d.getElementById('tip');
  let left=900,top=400;
  cell.getBoundingClientRect=()=>({left,right:left+20,top,bottom:top+22,width:20,height:22});
  tip.getBoundingClientRect=()=>({width:320,height:100});
  cell.click();
  assert.equal(tip.hidden,false);assert.equal(tip.style.left,'570px');assert.equal(tip.style.top,'400px');
  assert.ok(tip.textContent.includes(':514 ПолучитьПакет'));
  left=700;w.dispatchEvent(new w.Event('scroll'));assert.equal(tip.style.left,'370px');
  left=20;w.dispatchEvent(new w.Event('resize'));assert.equal(tip.style.left,'50px');
  top=720;w.dispatchEvent(new w.Event('scroll'));assert.equal(tip.style.top,'610px');
  d.dispatchEvent(new w.KeyboardEvent('keydown',{key:'Escape'}));assert.equal(tip.hidden,true);
  assert.ok(d.querySelector('style').textContent.includes('.score{grid-template-columns:repeat(2,minmax(0,1fr))}'));
  dom.window.close();
});

test('Brick examples and all matrix shades',()=>{
  for (const mode of ['diff','project']) {
    const {dom,d}=open(mode);
    const key=d.querySelector('.key .brick-legend');
    assert.equal(key.querySelectorAll('.brick').length,3);
    assert.equal(key.querySelectorAll('.svc').length,1);assert.equal(key.querySelectorAll('.dead').length,1);
    if(mode==='project') d.querySelector('.project-table .link').click();
    const legend=d.querySelector('.matrix-legend');
    assert.deepEqual([...legend.querySelectorAll('.cell')].map(n=>n.textContent),['1','2','4','7']);
    assert.equal(legend.querySelectorAll('.hsw').length,1);
    dom.window.close();
  }
});

test('Immediate card display, return navigation and form labels',()=>{
  const {dom,d,w}=open('project');
  const controls=[...d.querySelectorAll('input,select')];
  for (const n of controls) {assert.ok(n.id);assert.ok(n.name);assert.ok(n.getAttribute('aria-label'));}
  assert.equal(new Set(controls.map(n=>n.id)).size,controls.length);
  d.querySelector('.project-table .link').click();
  assert.equal(w.__scrolled.at(-1),d.querySelector('.card'));
  assert.ok(d.querySelector('.card caption').textContent.startsWith('Production calls to selected module'));
  [...d.querySelectorAll('.card button')].find(n=>n.textContent==='Back to list').click();
  assert.equal(w.__scrolled.at(-1),d.querySelector('.project-table').closest('section'));
  dom.window.close();
});

test('Scroll to the card even after loading more rows',()=>{
  const {dom,d,w}=open('project');
  const host=d.querySelector('.project-table').closest('section');
  const more=[...host.querySelectorAll('button')].find(n=>n.textContent==='Show more');
  more.click();more.click();
  [...d.querySelectorAll('.project-table .link')].at(-1).click();
  assert.equal(w.__scrolled.at(-1),d.querySelector('.card'));
  assert.equal(d.querySelector('.card').hidden,false);
  dom.window.close();
});

test('Sorting and filtering reset pagination',()=>{
  const {dom,d,w}=open('project');
  const table=d.querySelector('.project-table'), host=table.closest('section');
  const more=[...host.querySelectorAll('button')].find(n=>n.textContent==='Show more');
  more.click();more.click();assert.equal(table.querySelectorAll('tbody tr').length,300);
  d.querySelector('.sort').click();assert.equal(table.querySelectorAll('tbody tr').length,100);
  more.click();const select=host.querySelectorAll('select')[2];select.value='own';select.dispatchEvent(new w.Event('change'));
  assert.equal(table.querySelectorAll('tbody tr').length,100);
  more.click();const search=host.querySelector('input[type=search]');search.value='Модуль';search.dispatchEvent(new w.Event('input'));
  assert.equal(table.querySelectorAll('tbody tr').length,100);
  dom.window.close();
});

test('Empty searches and page resets after search, filters and sorting',()=>{
  const {dom,d,w}=open('project');
  const table=d.querySelector('.project-table'), host=table.closest('section');
  const more=[...host.querySelectorAll('button')].find(n=>n.textContent==='Show more');
  more.click();more.click();assert.equal(table.querySelectorAll('tbody tr').length,300);
  d.querySelector('.sort').click();assert.equal(table.querySelectorAll('tbody tr').length,100);
  more.click();d.getElementById('module-belonging').value='own';d.getElementById('module-belonging').dispatchEvent(new w.Event('change'));
  assert.equal(table.querySelectorAll('tbody tr').length,100);
  more.click();const search=d.querySelector('input[type=search]');search.value='Модуль';search.dispatchEvent(new w.Event('input'));
  assert.equal(table.querySelectorAll('tbody tr').length,100);
  search.value='НетТакогоМодуля';search.dispatchEvent(new w.Event('input'));
  assert.equal(table.querySelector('tbody').textContent,'No matches');
  assert.deepEqual([...table.querySelectorAll('thead th')].slice(-2).map(n=>n.textContent),['Hotspot','Pain zone']);
  assert.equal(table.querySelector('tbody td').colSpan,18);assert.equal(more.hidden,true);
  assert.equal(host.querySelector('[role=status]').textContent,'Showing 0 of 0 · total 1500');
  dom.window.close();
});

test('Break numeric ties by name then module key',()=>{
  const {dom,d}=open('project',r=>{
    r.head.modules=r.head.modules.slice(0,3);
    r.head.modules.forEach((m,i)=>{m.name=m.label=['Я','А','А'][i];r.head_metrics.modules.find(s=>s.module===m.key).ce=1;});
  });
  const sort=d.querySelectorAll('.sort')[7];sort.click();
  assert.deepEqual([...d.querySelectorAll('.project-table .link')].map(n=>n.textContent),['А','А','Я']);
  sort.click();assert.deepEqual([...d.querySelectorAll('.project-table .link')].map(n=>n.textContent),['А','А','Я']);
  dom.window.close();
});

test('Collapse long cycles and label edge and site counts',()=>{
  const {dom,d,w}=open('project',r=>{
    const modules=r.head.modules.slice(0,12).map(m=>m.key);
    r.head_metrics.cycles=[{modules,edges:[{from:modules[0],to:modules[1],sites:2}]}];
    const e=r.head.edges[0];r.head.edges=[{...e,from_module:modules[0],to:{internal:{module:modules[1],method:'ПолучитьПакет'}}},{...e,from_module:modules[0],line:50,to:{internal:{module:modules[1],method:'ПолучитьПакет'}}}];
  });
  const cycles=detail(d,'Cycles with edges and call sites');expand(cycles,w);
  const cycle=cycles.querySelector('details');
  assert.ok(cycle.firstElementChild.textContent.includes('2 more · edges: 1, sites: 2'));
  assert.equal(cycle.firstElementChild.textContent.split(' ↔ ').length,10);
  expand(cycle,w);assert.equal(cycle.querySelectorAll('.link').length,12);
  assert.ok(cycle.textContent.includes(':50'));
  dom.window.close();
});

test('Edge methods, site counts and query sections without raw keys or zero counts',()=>{
  const {dom,d,w}=open('query',r=>{
    const {a,b,edge}=queryFixture(r,'callees');
    r.query.roots[0].method=null;r.query.nodes.forEach(n=>n.method=null);
    r.query.sites=[edge(a,b,10),edge(a,b,11)];
  });
  expand(d.querySelector('.query-tree details'),w);
  const label=d.querySelector('.query-tree details details summary').textContent;
  assert.ok(label.includes('ПадьЛуг_Заказы.Пуск calls ПадьЛуг_ЗаплатыОтбор.Пуск (2 sites)'));
  assert.equal(d.querySelector('.key'),null);assert.equal(d.querySelector('.score'),null);
  assert.equal([...d.querySelectorAll('h2')].some(n=>n.textContent==='Findings by severity'),false);
  assert.equal([...d.querySelectorAll('details>summary')].some(n=>n.textContent.endsWith(' · 0')),false);
  dom.window.close();
  const empty=open('query',r=>{r.query.sites=[];r.query.nodes=[];r.query.roots=[];});
  assert.equal([...empty.d.querySelectorAll('h2')].some(n=>n.textContent==='Selected sites'),false);
  assert.equal(detail(empty.d,'All result nodes'),undefined);
  empty.dom.window.close();
});

test('All modes show settings as key-value rows without nulls',()=>{
  for (const mode of ['diff','project','query']) {
    const {dom,d,w}=open(mode);expand(detail(d,'Effective settings'),w);
    const table=d.querySelector('.settings-table');assert.ok(table);
    const row=[...table.querySelectorAll('tbody tr')].find(n=>n.firstChild.textContent==='thresholds_test.ce');
    assert.equal(row.lastChild.textContent,'9');
    assert.equal(table.textContent.includes('null'),false);
    assert.equal([...table.querySelectorAll('tbody tr')].find(n=>n.firstChild.textContent==='thresholds.ce').lastChild.textContent,'6');
    dom.window.close();
  }
});

test('Cap lists at 300 entries and preserve totals and remaining counts',()=>{
  const {dom,d,w}=open('diff',r=>{
    const p=r.head.provenance;
    p.unparsed=Array.from({length:300},(_,i)=>({file:`src/${i}.bsl`,line:null,reason:'Error'}));p.unparsed_total=305;
    p.sources={lsp:102,own:102,both:101};
  });
  const list=[...d.querySelectorAll('details')].filter(n=>n.firstElementChild.textContent==='Unparsed files · 305').at(-1);
  expand(list,w);
  assert.equal(list.querySelectorAll('li').length,100);
  list.querySelector('button').click();list.querySelector('button').click();
  assert.equal(list.querySelectorAll('li').length,300);
  assert.equal(list.querySelector('button').hidden,true);
  assert.ok(list.textContent.includes('5 more, see architecture.json for the full list'));
  assert.ok(list.textContent.includes('src/299.bsl'));assert.equal(list.textContent.includes('src/300.bsl'),false);
  assert.ok(d.querySelectorAll('.source-grid')[1].textContent.includes('BSL LS only · 102'));
  dom.window.close();
});

test('Separate change summaries from repository totals below',()=>{
  const {dom,d}=open('diff',r=>{
    Object.assign(r.head.totals,{modules:1234,methods:5678,edges:9012,cycles:13,lines:11111,topics:234,working_sites:345});
  });
  assert.deepEqual([...d.querySelectorAll('.score .now')].map(n=>n.textContent),['1','0','1','2']);
  assert.equal(d.querySelector('.diff-verdict').textContent.includes('1234'),false);
  assert.equal(d.querySelectorAll('.repository-totals')[1].textContent,'Entire repository: 1234 modules, 11111 lines, 5678 methods, 345 sites between production modules.');
  dom.window.close();
});

test('Keep findings visible and explain grouping only in diff mode',()=>{
  const note='The MR comment groups findings by cause, so it may have fewer items than this list.';
  const {dom,d,w}=open('diff',r=>{r.checks=[{text:'All files parsed.'}];});
  const heads=[...d.querySelectorAll('h2')].filter(n=>n.textContent==='Findings by severity');
  assert.equal(heads.length,1);
  const section=heads[0].closest('section');
  assert.equal(section.closest('details.secondary'),null);
  assert.equal(section.closest('details'),null);
  const following=w.Node.DOCUMENT_POSITION_FOLLOWING;
  assert.ok(section.compareDocumentPosition(d.getElementById('checks')) & following,'section precedes "Passed checks"');
  assert.ok(section.compareDocumentPosition(d.querySelector('details.secondary')) & following,'section precedes "Change details"');
  assert.equal(section.querySelectorAll('.findings-note').length,1);
  assert.equal(section.querySelector('.findings-note').textContent,note);
  assert.equal(section.querySelector('details').open,true);
  assert.ok(section.querySelector('details').firstElementChild.textContent.startsWith('Warnings'));
  assert.equal(section.querySelectorAll('.finding').length>0,true);
  dom.window.close();
  const project=open('project');
  const projectSection=[...project.d.querySelectorAll('h2')].find(n=>n.textContent==='Findings by severity').closest('section');
  assert.equal(projectSection.textContent.includes('The MR comment groups findings by cause'),false);
  assert.equal(project.d.querySelector('.findings-note'),null);
  project.dom.window.close();
});

test('Include rule IDs in finding headings',()=>{
  const {dom,d}=open('diff',r=>{r.findings.forEach(f=>Object.assign(f,{rule:'ce',title:'high outgoing coupling'}));});
  const titles=[...d.querySelectorAll('.finding h3')].map(n=>n.textContent);
  assert.ok(titles.length>0);
  assert.deepEqual([...new Set(titles)],['high outgoing coupling (ce)']);
  dom.window.close();
});

test('Local numbering, split colors and neutral Cohesion groups',()=>{
  const {dom,d}=open('diff');
  const before=boxes(d,'ERP:CommonModule.ПадьЛуг_Заплаты')[0],after=boxes(d,'ERP:CommonModule.ПадьЛуг_ЗаплатыПакеты')[0];
  for(const method of ['ПолучитьПакет','Служебная']) {
    const a=brick(before,method),b=brick(after,method);
    assert.equal(a.textContent,'1');assert.equal(b.textContent,'1');
    assert.equal(a.dataset.topic,b.dataset.topic);assert.equal(a.className,b.className);
  }
  assert.equal(brick(before,'ДобавитьОтбор').textContent,'2');
  assert.equal(after.querySelector('.swatch').textContent,'1. Пакеты (2 methods)');
  dom.window.close();
  const project=open('project',r=>{
    const module=[...r.head.modules].sort((a,b)=>a.name<b.name?-1:1)[0];
    const stats=r.head_metrics.modules.find(s=>s.module===module.key);stats.topic_source='lcom4';
    stats.topics.forEach((t,i)=>{t.source='lcom4';t.name='Component '+(1440+i);});
  });
  project.d.querySelector('.project-table .link').click();
  const card=project.d.querySelector('.card .mbox');
  assert.equal(card.querySelectorAll('.brick.m0').length,card.querySelectorAll('.brick').length);
  assert.deepEqual([...card.querySelectorAll('.lcom-group small')].map(n=>n.textContent),['1','2','3','4','1']);
  assert.equal(card.querySelector('.brick').textContent,'1');
  assert.equal(card.querySelector('.bricks').textContent.includes('1440'),false);
  project.dom.window.close();
});

test('Show splits first in source method order and collapse other changes',()=>{
  const {dom,d,w}=open('diff',r=>{
    r.diff.modules_split[0].into.reverse();
    const caller=r.head.modules.find(m=>m.name==='ПадьЛуг_Заказы');
    caller.methods.push({...caller.methods[0],name:'НовыйМетод'});
  });
  const first=d.querySelector('.cohesion-rows').firstElementChild;
  assert.equal(first.classList.contains('split-frame'),true);
  assert.deepEqual([...first.querySelectorAll('.after-grid .mbox')].map(n=>n.dataset.module),['ERP:CommonModule.ПадьЛуг_ЗаплатыПакеты','ERP:CommonModule.ПадьЛуг_ЗаплатыОтбор']);
  assert.equal(d.querySelector('.cohesion-rows').children.length,1);
  const others=detail(d,'Other changed modules (1)');
  assert.equal(others.open,false);expand(others,w);
  assert.equal(others.querySelectorAll('tbody>tr').length,1);
  assert.equal(others.querySelectorAll('.mbox').length,0);
  expand(others.querySelector('details'),w);
  assert.equal(others.querySelectorAll('.mbox').length,2);
  dom.window.close();
  const plain=open('diff-plain');
  assert.equal(plain.d.querySelector('.split-frame'),null);
  assert.equal(plain.d.querySelectorAll('.cohesion-rows .coh').length,3);
  assert.equal(plain.d.querySelector('#all-changed'),null);
  assert.deepEqual([...plain.d.querySelectorAll('.score .now')].map(n=>n.textContent),['2','1','0','1']);
  plain.dom.window.close();
});

test('Topic and file matrix hatches empty topics and shows focused totals',()=>{
  const {dom,d}=open('diff',r=>{
    r.base.edges=r.base.edges.filter(e=>e.to.internal?.method!=='ДобавитьОтбор');
    r.base.revision.label=r.base.revision.sha;
  });
  assert.deepEqual([...d.querySelectorAll('.score .was')].map(n=>n.textContent),['2','1','1','1']);
  assert.deepEqual([...d.querySelectorAll('.score .now')].map(n=>n.textContent),['1','0','1','2']);
  assert.equal(d.querySelector('.revisions').textContent,'BEFORE c0de00ed → AFTER 10481abc');
  const before=d.querySelector('.matrix'), after=d.querySelectorAll('.matrix')[1];
  assert.equal(before.querySelectorAll('.file-row').length,1);assert.equal(after.querySelectorAll('.file-row').length,1);
  assert.equal(before.querySelector('tbody .file').textContent,'ПадьЛуг_Заказы 1 extra topic');
  assert.equal(before.querySelector('tbody .file').title,'ERP/src/CommonModules/ПадьЛуг_Заказы/Module.bsl');
  assert.equal(before.querySelector('tbody .topic-hatch').textContent,'·');
  assert.equal(before.querySelectorAll('tbody .topic-hatch .cell').length,0);
  assert.deepEqual([...before.querySelectorAll('tfoot td')].map(n=>n.textContent),['1','0','1']);
  assert.deepEqual([...after.querySelectorAll('tfoot td')].map(n=>n.textContent),['1','1','2']);
  const more=[...d.querySelectorAll('.matrix-panel button')].filter(n=>n.textContent.startsWith('Show more files'));
  assert.deepEqual(more.map(n=>n.hidden),[true,true]);
  d.getElementById('all-changed').click();
  assert.equal(d.querySelector('.matrix').hasAttribute('data-split'),false);
  assert.equal(d.querySelector('.matrix .module').textContent,'ПадьЛуг_Заказы');
  dom.window.close();
});

test('Shared matrix excludes neighboring targets and preserves expanded rows across pages',()=>{
  const {dom,d}=open('diff-plain',r=>{
    const caller=r.head.modules.find(m=>m.name==='ПадьЛуг_Заказы'),old=r.base.modules.find(m=>m.name==='ПадьЛуг_Заплаты');
    const part=r.head.modules.find(m=>m.name==='ПадьЛуг_ЗаплатыПакеты'),site=r.head.edges[0];
    r.head.edges=[];r.base.edges=[];
    r.diff.modules_added=[];
    for(let i=0;i<30;i++) {
      const module={...part,key:'ERP:CommonModule.Часть'+String(i).padStart(2,'0'),name:'Часть'+i,label:'Часть'+i};
      r.head.modules.push(module);r.diff.modules_added.push(module.key);
      for(let j=0;j<65;j++) {
        const from={...caller,key:'ERP:CommonModule.Файл'+j,name:'Файл'+j,label:'Файл'+j,path:'ERP/src/Файл'+j+'/Module.bsl'};
        if(i===0) {r.head.modules.push(from);r.base.modules.push(from);}
        r.head.edges.push({...site,file:from.path,from_module:from.key,to:{internal:{module:module.key,method:'ПолучитьПакет'}}});
        if(i===0) r.base.edges.push({...site,file:from.path,from_module:from.key,to:{internal:{module:old.key,method:'ПолучитьПакет'}}});
      }
    }
    // The caller changed but the target lies outside the changed set.
    const outside={...caller,key:'ERP:CommonModule.ВнешнийСосед',name:'ВнешнийСосед',label:'ВнешнийСосед'};r.head.modules.push(outside);
    r.head.edges.push({...site,from_module:part.key,file:part.path,to:{internal:{module:outside.key,method:'ПолучитьПакет'}}});
  });
  assert.deepEqual([...d.querySelectorAll('.matrix tbody')].map(n=>n.querySelectorAll('.file-row').length),[60,60]);
  assert.equal([...d.querySelectorAll('.matrix .module')].some(n=>n.textContent==='ВнешнийСосед'),false);
  [...d.querySelectorAll('button')].find(n=>n.textContent.startsWith('Show more files')&&!n.hidden).click();
  assert.deepEqual([...d.querySelectorAll('.matrix tbody')].map(n=>n.querySelectorAll('.file-row').length),[65,65]);
  [...d.querySelectorAll('button')].find(n=>n.textContent==='Next modules').click();
  assert.deepEqual([...d.querySelectorAll('.matrix tbody')].map(n=>n.querySelectorAll('.file-row').length),[65,65]);
  assert.deepEqual([...d.querySelectorAll('.matrix')].map(n=>n.querySelector('.module').dataset.column),['ERP:CommonModule.Часть22','ERP:CommonModule.Часть22']);
  assert.deepEqual([...d.querySelectorAll('.matrix-panel>button')].map(n=>n.hidden),[true,true]);
  dom.window.close();
});

test('Wrap after separators and preserve the full title on truncated headings',()=>{
  const {dom,d}=open('diff');
  for(const wbr of d.querySelectorAll('wbr')) assert.match(wbr.previousSibling.textContent,/[\/_]$/u);
  const header=d.querySelector('.matrix .module');
  assert.equal(header.title,header.textContent);
  const css=d.querySelector('style').textContent;
  assert.ok(css.includes('.matrix th.file{white-space:normal;overflow-wrap:anywhere}'));
  assert.ok(css.includes('text-overflow:ellipsis'));
  assert.ok(css.includes('grid-template-columns:minmax(0,1fr) 28px minmax(0,1.4fr)'));
  dom.window.close();
});

test('Valid tree structure, direction labels and hidden pagination at the end',()=>{
  const {dom,d,w}=open('query',r=>{
    const {a,b,edge}=queryFixture(r,'both');r.query.sites=[edge(b,a,10),edge(b,a,11)];
  });
  expand(d.querySelector('.query-tree details'),w);
  assert.equal(d.querySelectorAll('.query-tree li>li').length,0);
  assert.ok(d.querySelector('.query-tree details details summary').textContent.includes('ПадьЛуг_Заказы.Пуск called by ПадьЛуг_ЗаплатыОтбор.Пуск (2 sites)'));
  assert.deepEqual([...d.querySelectorAll('.query-tree button')].filter(n=>n.textContent.startsWith('Show more')).map(n=>n.hidden),[true]);
  dom.window.close();
  const many=open('query',r=>{
    const {a,b,node,edge}=queryFixture(r,'callees');r.query.depth=1;r.query.nodes=[node(a,0)];r.query.sites=[];
    for(let i=0;i<101;i++) {
      const child={...b,key:'ERP:CommonModule.Узел'+i,name:'Узел'+i,label:'Узел'+i};r.head.modules.push(child);
      r.query.nodes.push(node(child,1));r.query.sites.push(edge(a,child,i));
    }
  });
  expand(many.d.querySelector('.query-tree details'),many.w);
  const more=[...many.d.querySelectorAll('.query-tree button')].find(n=>n.textContent.startsWith('Show more'));
  assert.equal(more.hidden,false);assert.equal(many.d.querySelectorAll('.query-tree ul.list>li').length,100);
  more.click();assert.equal(more.hidden,true);assert.equal(many.d.querySelectorAll('.query-tree ul.list>li').length,101);
  assert.equal(many.d.querySelectorAll('.query-tree li>li').length,0);many.dom.window.close();
});

test('Sort numbers descending then ascending and keep lists open',()=>{
  const {dom,d}=open('project',r=>{
    r.head.modules=r.head.modules.slice(0,3);
    for(const [i,m] of r.head.modules.entries()) {m.name=m.label='А'+i;r.head_metrics.modules.find(s=>s.module===m.key).ce=[2,10,4][i];}
  });
  const sort=d.querySelectorAll('.sort')[7];sort.click();
  const values=()=>[...d.querySelectorAll('.project-table tbody tr')].map(n=>n.children[7].textContent);
  assert.deepEqual(values(),['10','4','2']);sort.click();assert.deepEqual(values(),['2','4','10']);
  assert.equal(detail(d,'Cycles with edges and call sites').open,true);
  assert.equal(detail(d,'Modules over thresholds').open,true);
  dom.window.close();
});

test('Explain Instability, Cohesion and topics and inflect card counts consistently',()=>{
  for(const [n,file,site] of [[1,'1 file','1 site'],[2,'2 files','2 sites'],[5,'5 files','5 sites'],[11,'11 files','11 sites'],[21,'21 files','21 sites'],[22,'22 files','22 sites'],[25,'25 files','25 sites']]) {
    const {dom,d}=open('diff',r=>{const stats=r.base_metrics.modules.find(s=>s.module.endsWith('Заплаты'));stats.ca_files=n;stats.ca_sites=n;});
    assert.equal(d.querySelector('.before-box .metrics .neutral').textContent,file+' · '+site);
    assert.ok(d.querySelector('.instability-key').textContent.includes('Outgoing coupling / (Incoming coupling by file + Outgoing coupling)'));
    assert.ok(d.querySelector('.instability-key').textContent.includes('Values near 0'));
    const help=[...d.querySelectorAll('.before-box .metrics span')].find(n=>n.textContent.startsWith('Cohesion'));
    assert.ok(help.title.includes('Counts can differ'));
    dom.window.close();
  }
});


test('Pair renames without splits and collapse ordinary changes',()=>{
  const {dom,d}=open('diff-plain',r=>{
    const old=r.diff.modules_removed[0],next=r.diff.modules_added[0];
    r.diff.modules_renamed=[{from:old,to:next}];
    r.diff.modules_removed=[];r.diff.modules_added=r.diff.modules_added.filter(k=>k!==next);
  });
  const pair=d.querySelector('.cohesion-rows .coh');
  assert.equal(pair.querySelector('.before-box .mbox').dataset.module,'ERP:CommonModule.ПадьЛуг_Заплаты');
  assert.equal(pair.querySelector('.after-grid .mbox').dataset.module,'ERP:CommonModule.ПадьЛуг_ЗаплатыПакеты');
  assert.equal(d.querySelectorAll('.cohesion-rows .coh').length,2);
  assert.equal(detail(d,'Other changed modules').open,false);
  assert.deepEqual([...d.querySelectorAll('.score .now')].map(n=>n.textContent),['1','0','1','1']);
  dom.window.close();
});

test('Rank files by topic count excluding outgoing, internal and external sites',()=>{
  const {dom,d}=open('diff',r=>{
    const caller=r.head.modules.find(m=>m.name==='ПадьЛуг_Заказы'), donor=r.base.modules.find(m=>m.name==='ПадьЛуг_Заплаты'), site=r.base.edges[0];
    const one={...caller,key:'ERP:CommonModule.А',name:'А',label:'А',path:'ERP/src/А/Module.bsl'};
    r.base.modules.push(one);r.head.modules.push(one);
    r.base.edges.push({...site,from_module:one.key,file:one.path,to:{internal:{module:donor.key,method:'ПолучитьПакет'}}});
    r.base.edges.push({...site,from_module:donor.key,file:donor.path});
    r.base.edges.push({...site,to:{external:{module:'Внешний',method:'Проверить'}}});
    r.base.edges.push({...site,kind:'by_name'});
  });
  const before=d.querySelector('.matrix');
  assert.deepEqual([...before.querySelectorAll('.file-row')].map(n=>n.dataset.file),['ERP/src/CommonModules/ПадьЛуг_Заказы/Module.bsl','ERP/src/А/Module.bsl']);
  assert.deepEqual([...before.querySelectorAll('.row-group')].map(n=>n.textContent),['Uses: 2 topics','Uses: 1 topic']);
  assert.deepEqual([...before.querySelectorAll('tfoot td')].map(n=>n.textContent),['2','1','3']);
  assert.equal(before.querySelectorAll('.topic-hatch').length,1);
  assert.equal(d.querySelectorAll('.matrix')[1].querySelectorAll('.file-row').length,2);
  dom.window.close();
});

test('Size matrix columns to content, wrap names and keep badges intact',()=>{
  for(const width of [1290,946]) {
    const {dom,d,w}=open('diff',r=>{
      const split=r.diff.modules_split[0],part=r.head.modules.find(m=>m.key===split.into[0]);
      for(let i=2;i<8;i++) {const key='ERP:CommonModule.ПадьЛуг_ЗаплатыЧасть'+i;r.head.modules.push({...part,key,name:'ПадьЛуг_ЗаплатыЧасть'+i,label:'ПадьЛуг_ЗаплатыЧасть'+i});split.into.push(key);}
      for(const side of [r.base,r.head]) {
        const caller=side.modules.find(m=>m.name==='ПадьЛуг_Заказы');
        caller.name=caller.label='ПадьЛуг_ПередачаВоВнешнийКаталогСерверСопроводительныеДанные';
      }
    },width);
    const pair=d.querySelector('.matrix-pair');
    assert.equal(pair.classList.contains('side-by-side'),false);
    for(const table of pair.querySelectorAll('.matrix')) {
      assert.equal(table.querySelectorAll('th.module').length,8);
      // Allow 330 px for the long name, eight 66 px columns and 60 px for totals.
      assert.equal(Number(table.dataset.contentWidth),330+8*66+60);
      assert.ok(Number(table.dataset.contentWidth)<=width);
      assert.equal(table.querySelector('tbody .file').title,'ERP/src/CommonModules/ПадьЛуг_Заказы/Module.bsl');
    }
    w.__matrixWidth=2000;w.dispatchEvent(new w.Event('resize'));
    assert.equal(pair.classList.contains('side-by-side'),true);
    w.__matrixWidth=width;w.dispatchEvent(new w.Event('resize'));
    assert.equal(pair.classList.contains('side-by-side'),false);
    const css=d.querySelector('style').textContent;
    assert.ok(css.includes('.matrix th.file{white-space:normal;overflow-wrap:anywhere}'));
    assert.ok(css.includes('.matrix .row-group th,.fan,.extra-topics{white-space:nowrap}'));
    dom.window.close();
  }
  const small=open('diff',()=>{},946);
  assert.equal(small.d.querySelector('.matrix-pair').classList.contains('side-by-side'),true);
  small.dom.window.close();
});

test('Undefined values sort last in every numeric column',()=>{
  for(const [field,column] of [['lines',4],['methods',5],['exports',6],['ce',7],['ca_files',8],['ca_sites',9],['instability',10],['lcom4',11],['topic_count',12]]) {
    const {dom,d}=open('project',r=>{
      r.head.modules=r.head.modules.slice(0,4);
      r.head.modules.forEach((m,i)=>{m.name=m.label='А'+i;r.head_metrics.modules.find(s=>s.module===m.key)[field]=[null,0,1,null][i];});
      r.head_metrics.modules=r.head_metrics.modules.filter(s => s.module!==r.head.modules[3].key && (field==='instability' || s.module!==r.head.modules[0].key));
    });
    const sort=d.querySelectorAll('.sort')[column];
    const values=()=>[...d.querySelectorAll('.project-table tbody tr')].map(n=>n.children[column].textContent);
    sort.click();assert.deepEqual(values(),[field==='instability'?'1.00':'1',field==='lcom4'?'—':field==='instability'?'0.00':'0','—','—'],field+' descending');
    sort.click();assert.deepEqual(values(),[field==='lcom4'?'—':field==='instability'?'0.00':'0',field==='instability'?'1.00':'1','—','—'],field+' ascending');
    dom.window.close();
  }
});

test('Wrap long names and show the full path in the title',()=>{
  const {dom,d,w}=open('diff');
  const label=d.querySelector('.matrix tbody .file');
  assert.equal(w.getComputedStyle(label).overflowWrap,'anywhere');
  assert.equal(w.getComputedStyle(label).maxWidth,'none');
  assert.equal(label.title,'ERP/src/CommonModules/ПадьЛуг_Заказы/Module.bsl');
  dom.window.close();
});

test('Keep badges and group labels together',()=>{
  const {dom,d,w}=open('diff',r=>{r.base.edges=r.base.edges.filter(e=>e.to.internal?.method!=='ДобавитьОтбор');});
  assert.equal(w.getComputedStyle(d.querySelector('.row-group th')).whiteSpace,'nowrap');
  assert.equal(w.getComputedStyle(d.querySelector('.extra-topics')).whiteSpace,'nowrap');
  const badge=w.document.createElement('span');badge.className='fan';d.body.append(badge);
  assert.equal(w.getComputedStyle(badge).whiteSpace,'nowrap');
  dom.window.close();
});

test('Donor and part prefixes including missing prefixes and empty suffixes',()=>{
  for(const [donor,parts,expected] of [
    ['ПадьЛуг_Заплаты',['ПадьЛуг_ЗаплатыПакеты','ПадьЛуг_ЗаплатыОтбор'],['Пакеты','Отбор']],
    ['Донор',['Пакеты','Отбор'],['Пакеты','Отбор']],
    ['Общее',['Общее','ОбщееОтбор'],['Общее','Отбор']]
  ]) {
    const {dom,d}=open('diff',r=>{
      const split=r.diff.modules_split[0];const donorModule=r.base.modules.find(m=>m.key===split.from);donorModule.name=donorModule.label=donor;
      split.into.forEach((key,i)=>{const part=r.head.modules.find(m=>m.key===key);part.name=part.label=parts[i];});
      split.into.forEach((key,i)=>{r.head_metrics.modules.find(s=>s.module===key).topics[0].name=key;});
      for(const side of [r.base_metrics,r.head_metrics]) for(const stats of side.modules) for(const topic of stats.topics) {
        const i=split.into.indexOf(topic.name);if(i>=0) topic.label=parts[i];
      }
    });
    assert.deepEqual([...d.querySelector('.before-box').querySelectorAll('.swatch')].map(n=>n.textContent),['1. '+expected[0]+' (2 methods)','2. '+expected[1]+' (1 method)']);
    assert.deepEqual([...d.querySelectorAll('.after-grid .swatch')].map(n=>n.textContent),['1. '+expected[0]+' (2 methods)','2. '+expected[1]+' (1 method)']);
    dom.window.close();
  }
});

test('Before and after values and changed body counts',()=>{
  const {dom,d,w}=open('diff',r=>{
    const key=r.head.modules.find(m=>m.name==='ПадьЛуг_Заказы').key;
    const was=r.base_metrics.modules.find(s=>s.module===key),now=r.head_metrics.modules.find(s=>s.module===key);
    Object.assign(was,{ce:11,lines:179,methods:12});Object.assign(now,{ce:14,lines:181,methods:13});
    r.diff.body_changes={[key]:2};
  });
  expand(detail(d,'Other changed modules'),w);
  const text=d.querySelector('.other-modules tbody tr').lastElementChild.textContent;
  for(const expected of ['Outgoing coupling 11 → 14','lines 179 → 181','methods 12 → 13','body changed: 2 methods']) assert.ok(text.includes(expected),text);
  dom.window.close();
});

test('Place the verdict under the heading and metrics before details with a collapsed legend',()=>{
  const {dom,d,w}=open('diff');
  const header=d.querySelector('header'),title=header.querySelector('h1');
  assert.equal(title.nextElementSibling.className,'diff-verdict');
  assert.equal(header.querySelector('.diff-verdict').nextElementSibling.className,'score');
  const service=header.querySelector('.run-info');
  assert.ok(service.textContent.includes('code 74'));assert.ok(service.textContent.includes('Java'));
  const key=header.querySelector('details.key');assert.equal(key.open,false);
  assert.equal(key.querySelector('summary').textContent,'Color key');
  expand(key,w);assert.ok(key.textContent.includes('Outgoing coupling / (Incoming coupling by file + Outgoing coupling)'));
  assert.equal(header.lastElementChild,key);
  dom.window.close();
});

console.log('DOM regressions passed: '+passed);
if(failures.length) {console.error(failures.join('\n'));process.exitCode=1;}
"#;
