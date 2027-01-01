#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Interface areas across map views.

#[path = "html_support/dom.rs"]
mod dom;
#[path = "../examples/sample_report.rs"]
#[allow(dead_code)]
mod samples;

use std::io::Write;
use std::process::{Command, Stdio};

#[test]
#[ignore = "Requires BSLA_HTML_NODE and BSLA_HTML_JSDOM"]
fn regions_participate_in_thresholds_cards_tables_and_matrix() {
    let Some(node) = dom::node_with_jsdom("regions_participate_in_thresholds_cards_tables_and_matrix") else {
        return;
    };
    let mut project = samples::plain_diff_report();
    project.mode = bsla_core::ReportMode::Project;
    let pages: Vec<_> = [project, samples::plain_diff_report()]
        .iter()
        .map(bsla_report::render_html)
        .collect();
    let mut child = Command::new(node)
        .args(["-e", SCRIPT])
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
}

const SCRIPT: &str = r#"
const fs=require('node:fs'),assert=require('node:assert/strict');
const {JSDOM,VirtualConsole}=require(process.env.BSLA_HTML_JSDOM);
const pages=JSON.parse(fs.readFileSync(0,'utf8'));
const key='ERP:CommonModule.ПадьЛуг_Заказы';
function open(html,mutate){
  const errors=[],vc=new VirtualConsole();vc.on('jsdomError',e=>errors.push(e.message));
  html=html.replace('const R = unpackPage(JSON.parse(document.getElementById("report").textContent));','const R = unpackPage(JSON.parse(document.getElementById("report").textContent)); window.__mutate(R);');
  const dom=new JSDOM(html,{runScripts:'dangerously',pretendToBeVisual:true,virtualConsole:vc,beforeParse(w){w.__mutate=mutate;w.HTMLElement.prototype.scrollIntoView=function(){};w.requestAnimationFrame=fn=>fn();}});
  assert.deepEqual(errors,[]);return dom;
}
function prepare(r){
  r.settings.effective.thresholds.ce=0;r.settings.effective.thresholds.module_lines=0;r.settings.effective.thresholds.topics=1;
  const module=r.head.modules.find(m=>m.key===key),stats=r.head_metrics.modules.find(m=>m.module===key);
  module.methods[0].export=true;module.methods[1].export=true;
  const names=module.methods.filter(m=>m.export).map(m=>m.name);
  assert.ok(names.length>=2);
  Object.assign(stats,{topic_source:'regions',topic_count:2,topics:[{name:'Расчёты',source:'regions',methods:[names[0]]},{name:'Печать',source:'regions',methods:[names[1]]},{name:'Запасная',source:'lcom4',methods:[names[0]]}]});
  return {module,stats,names};
}
let dom=open(pages[0],r=>{prepare(r);});
let d=dom.window.document;
const over=[...d.querySelectorAll('details')].find(n=>n.firstElementChild.textContent.startsWith('Modules over thresholds'));
assert.ok(over.textContent.includes('ПадьЛуг_Заказы'));
const row=[...d.querySelectorAll('.project-table tbody tr')].find(n=>n.children[0].textContent==='ПадьЛуг_Заказы');
assert.equal(row.children[12].querySelector('.hatch').textContent,'2');
row.querySelector('button').click();
assert.ok([...d.querySelectorAll('.metrics .hatch')].some(n=>n.textContent.includes('2 topics')));
dom.window.close();
dom=open(pages[1],r=>{
 const {module,stats,names}=prepare(r);
 r.diff.modules_split=[];r.diff.modules_changed=[key];r.diff.modules_added=[];r.diff.metric_deltas=r.diff.metric_deltas.filter(m=>m.head_module===key);
 const caller=r.head.modules.find(m=>m.key!==key),site=r.head.edges.find(e=>e.kind==='call');
 r.head.edges=[{...site,kind:'call',from_module:caller.key,file:caller.path,to:{internal:{module:key,method:names[0]}}}];
 stats.callers=[{module:caller.key,test:false,methods_used:[names[0]],topics_used:['Расчёты']}];
});
d=dom.window.document;
const after=[...d.querySelectorAll('.matrix')].at(-1);
assert.equal(after.querySelectorAll('.topic-hatch').length,1);
assert.ok(after.textContent.includes('1 extra topic'),after.textContent);
dom.window.close();
console.log('Regions: checked threshold list, table, card and matrix');
"#;
