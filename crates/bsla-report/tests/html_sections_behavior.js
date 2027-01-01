const assert=require('node:assert/strict');
const fs=require('node:fs');
const {JSDOM,VirtualConsole}=require(process.env.BSLA_HTML_JSDOM);
const pages=JSON.parse(fs.readFileSync(0,'utf8'));
let passed=0;
function open(mode='full',mutate=()=>{}) {
  const errors=[],vc=new VirtualConsole();vc.on('jsdomError',e=>errors.push(e.message));
  const dom=new JSDOM(pages[mode].replace('const R = unpackPage(JSON.parse(document.getElementById("report").textContent));','const R = unpackPage(JSON.parse(document.getElementById("report").textContent));window.__mutate(R);'),{runScripts:'dangerously',virtualConsole:vc,beforeParse(w){w.__mutate=mutate;w.HTMLElement.prototype.scrollIntoView=()=>{};w.requestAnimationFrame=fn=>fn();}});
  assert.deepEqual(errors,[]);return {dom,d:dom.window.document,w:dom.window};
}
function expand(n,w){assert.ok(n);n.open=true;n.dispatchEvent(new w.Event('toggle'));return n;}
function detail(host,title){return [...host.querySelectorAll('details')].find(n=>n.firstElementChild.textContent.startsWith(title));}
function test(label,run){try{run();passed++;console.log('OK '+label);}catch(e){console.error(label+': '+e.stack);process.exitCode=1;}}
test('Reference metrics include locations, chains, server names and card details',()=>{
  const {dom,d,w}=open('reference');const host=d.getElementById('reference');
  const envy=expand(detail(host,'Feature envy candidates'),w);
  assert.equal(envy.querySelector('li').textContent,'Document.Заказ/Manager.Итог (line 3) → Данные: sites 6, internal 1');
  const depth=expand(detail(host,'Chain depth'),w);
  assert.deepEqual([...depth.querySelectorAll('li')].map(n=>n.textContent),['Document.Заказ/Manager: depth 1, chain: Document.Заказ/Manager → Данные','Данные: depth 0, chain: Данные']);
  const server=expand(detail(host,'Server calls'),w);
  assert.equal(server.querySelector('li').textContent,'Document.Заказ/Manager.Итог (line 3): server calls 4, in loops 1');
  const pass=expand(detail(host,'Server call forwarding'),w);
  assert.equal(pass.querySelector('li').textContent,'Данные: lines 50, server entry points forwarding calls 1 / 1 (100.0%)');
  [...d.querySelectorAll('.project-table tbody button')].find(n=>n.textContent==='Данные').click();
  assert.equal(d.querySelector('.card .pass-through').textContent,'Server entry points that forward calls: 1 / 1.');
  [...d.querySelectorAll('.project-table tbody button')].find(n=>n.textContent==='Document.Заказ/Manager').click();
  assert.equal(d.querySelector('.card .reference-depth').textContent,'Depth: 1, chain: Document.Заказ/Manager → Данные.');
  assert.equal(host.textContent.includes('CommonModule.'),false);dom.window.close();
});
test('A cycle forms one chain vertex containing all members',()=>{
  const {dom,d,w}=open('reference',r=>{
    const keys=r.head_metrics.modules.map(m=>m.module);
    r.head_metrics.cycles=[{modules:[keys[1],keys[0]],edges:[]}];
    r.head_metrics.modules.forEach(m=>{m.depth=0;m.depth_next=null;});
  });
  const depth=expand(detail(d.getElementById('reference'),'Chain depth'),w);
  assert.deepEqual([...depth.querySelectorAll('li')].map(n=>n.textContent),['Данные: depth 0, chain: cycle: Данные, Document.Заказ/Manager']);dom.window.close();
  const unicode=open('reference',r=>{
    const keys=r.head_metrics.modules.map(m=>m.module);
    const extra=['ERP:CommonModule.\uFB00','ERP:CommonModule.\u{10400}'];
    r.labels.modules[extra[0]]='\uFB00';r.labels.modules[extra[1]]='\u{10400}';
    r.head_metrics.cycles=[{modules:[extra[1],keys[0],extra[0],keys[1]],edges:[]}];
    r.head_metrics.modules.forEach(m=>{m.depth=0;m.depth_next=null;});
  });
  const rows=expand(detail(unicode.d.getElementById('reference'),'Chain depth'),unicode.w);
  assert.equal(rows.querySelector('li').textContent,'Данные: depth 0, chain: cycle: Данные, \uFB00, \u{10400} and 1 more');unicode.dom.window.close();
});
test('Query roots show global depth and unavailable history',()=>{
  const {dom,d,w}=open('reference_query');
  const root=expand(detail(d.getElementById('reference'),'Query roots'),w);
  assert.ok(root.textContent.includes('Document.Заказ/Manager.Итог: depth 1, caller modules 2, wide commits: history unavailable, chain: Document.Заказ/Manager → Данные'));
  assert.deepEqual([...root.querySelectorAll('code')].map(n=>n.textContent),['Document.Заказ/Manager','Данные']);dom.window.close();
});
test('Subsystem coverage, matrix and complete violations',()=>{
  const {dom,d,w}=open();const host=d.getElementById('subsystems');
  assert.ok(host.querySelector('.coverage').textContent.includes('3 / 4 (75.0%)'));
  const matrix=expand(detail(host,'Component dependency matrix'),w).querySelector('table');
  const cell=matrix.querySelector('[data-from="ERP:Продажи"][data-to="ERP:Склад"]');
  assert.equal(cell.textContent,'7');assert.equal(cell.classList.contains('mutual'),true);assert.equal(cell.classList.contains('cycle'),true);
  assert.equal(cell.title,'Document.Заказ/Manager → Данные\nInterface: methods 1 / 4 (25.0%), modules 1 / 2 (50.0%)');
  const violations=expand(detail(host,'Contract violations'),w);
  assert.ok(violations.textContent.includes('Слои: layers: Данные must not call Интерфейс (call from Document.Заказ/Manager to Данные)'));
  assert.equal(violations.querySelector('li li').textContent,'ERP/А.bsl:4');
  assert.equal(matrix.querySelector('th:nth-child(2)').textContent,pages.component_label);
  dom.window.close();
});
test('History counts, rankings, markers and filtering',()=>{
  const {dom,d,w}=open();const host=d.getElementById('history');
  assert.equal(host.querySelector('.history-window').textContent,'Window: 2025-12-01 to 2026-12-01. Commits touching production modules: 12, included: 10, with a task: 8, without a task number: 20.0%.');
  assert.equal(host.textContent.includes('Total commits in the window'),false);
  for(const title of ['Hotspots','Pain zone','Strong pairs','Tasks per module']) expand(detail(host,title),w);
  assert.ok(host.textContent.includes('Document.Заказ/Manager: 8 changes, 3 tasks, wide commits 25.0%, hotspot, pain zone'));
  assert.ok(host.textContent.includes('shared commits 3, strength 0.50, same family: no, same component: no, static link: no, hidden link'));
  const tasks=[...d.querySelectorAll('.sort')].find(n=>n.textContent==='Tasks');tasks.click();
  assert.deepEqual([...d.querySelectorAll('.project-table tbody tr')].map(n=>n.children[14].textContent),['3','1']);
  const filter=d.querySelector('input[aria-label="Hotspot"]');filter.click();
  assert.deepEqual([...d.querySelectorAll('.project-table tbody tr')].map(n=>n.firstElementChild.textContent),['Document.Заказ/Manager']);
  dom.window.close();
});
test('Architecture groups and permitted entry modules',()=>{
  for(const [kind,expected] of [
    ['layers','layers: Данные must not call Интерфейс'],
    ['forbidden','forbidden direction: Данные must not call Интерфейс'],
    ['independent','independent groups: Данные must not call Интерфейс'],
    ['only_through','entry to group Интерфейс only via Данные']
  ]) {
    const {dom,d,w}=open('full',r=>{
      const a=r.settings.effective.architecture;
      for(const key of ['layers','forbidden','independent','only_through'])a[key]=[];
      a[kind]=[{name:'Проверка',modules:['Данные']}];
      const v=r.components.contract_violations[0];v.contract='Проверка';v.entry_modules=kind==='only_through' ? [v.to] : [];
      if(kind==='only_through')v.from_group=null;
    });
    const block=expand(detail(d.getElementById('subsystems'),'Contract violations'),w);
    const row=block.querySelector('li').cloneNode(true);row.querySelectorAll('ul,button').forEach(n=>n.remove());
    assert.equal(row.textContent,`Проверка: ${expected} (call from Document.Заказ/Manager to Данные)`);
    assert.deepEqual([...block.querySelectorAll('li li')].map(n=>n.textContent),['ERP/А.bsl:4']);
    assert.equal(block.textContent.includes('null'),false);dom.window.close();
  }
});
test('Boundary groups, exceptions and external labels',()=>{
  const {dom,d,w}=open();const host=d.getElementById('boundaries');
  for(const title of ['Internal methods of other','Internal modules of the base','Calls to overridable','Overridable module dependencies','Exports outside interface']) {
    const block=expand(detail(host,title),w);for(const nested of [...block.querySelectorAll('details')])expand(nested,w);
  }
  for(const [title,expected] of [
    ['Internal methods of other','Данные → Document.Заказ/Manager.Итог · ERP/Б.bsl:8 · tests · allowed: family'],
    ['Calls to overridable','Данные → Document.Заказ/Manager.Входящий · ERP/Б.bsl:18 · tests · allowed: family'],
    ['Overridable module dependencies','Document.Заказ/Manager → Данные.Исходящий · ERP/А.bsl:28 · tests · allowed: family']
  ]) assert.deepEqual([...detail(host,title).querySelectorAll('li li')].map(n=>n.textContent),[expected]);
  assert.ok(host.textContent.includes('Document.Заказ/Manager → Document.Основание/Manager.Проверить · ERP/А.bsl:4'));
  const shape=expand(detail(host,'Invalid overridable method declarations'),w);assert.ok(shape.textContent.includes('Данные.Пуск · ERP/Б.bsl:9'));
  const hooks=expand(detail(host,'Interceptors: Around'),w);assert.ok(hooks.textContent.includes('Document.Заказ/Manager.Итог · ERP/А.bsl:3 · target: Document.Заказ/Manager.ИтогБазы · interceptor without ProceedWithCall'));
  const sdp=expand(detail(host,'Stable dependency principle violations'),w);assert.ok(sdp.textContent.includes('Document.Заказ/Manager (Instability 0.10) → Данные (Instability 0.80)'));
  assert.equal(host.textContent.includes('Documents.'),false);dom.window.close();
});
test('Boundary headings inflect module and site counts independently',()=>{
  // Only 1 is singular. Counts such as 11 and 21 take the plural.
  for(const [targets,expected] of [
    [['М1','М1','М2'],'Internal methods of other modules · 2 modules, 3 sites'],
    [['М1'],'Internal methods of other modules · 1 module, 1 site'],
    [['М1','М2','М3','М4','М5'],'Internal methods of other modules · 5 modules, 5 sites'],
    [Array.from({length:21},(_,i)=>'М'+(i%11)),'Internal methods of other modules · 11 modules, 21 sites']
  ]) {
    const {dom,d}=open('full',r=>{const call=r.boundaries.private_calls[0];r.boundaries.private_calls=targets.map((to,i)=>({...call,to,line:i+1}));});
    const summary=d.getElementById('boundaries').querySelector('details>summary');
    assert.equal(summary.textContent,expected);dom.window.close();
  }
  const {dom,d}=open('full',r=>{r.boundaries.overridable_calls=Array.from({length:12},(_,i)=>({...r.boundaries.overridable_calls[0],to:'Н'+(i%4),line:i+1}));});
  assert.ok([...d.getElementById('boundaries').querySelectorAll('details>summary')].some(n=>n.textContent==='Calls to overridable modules · 4 modules, 12 sites'));dom.window.close();
});
test('Finding title, advice, common cause, eleven sites and checks',()=>{
  const {dom,d}=open();const finding=d.querySelector('.finding');
  assert.equal(finding.querySelector('h3').textContent,'Increased coupling (ce)');assert.equal(finding.querySelector('h3 + p + p').textContent,'Check new dependencies.');
  assert.equal(finding.querySelector('.advice').textContent,'What to do: Check calls.');
  assert.deepEqual([...d.querySelectorAll('.finding-module')].map(n=>n.textContent),['Document.Заказ/Manager','Данные']);
  assert.equal(finding.querySelector('.cause').textContent,'Common cause: module Данные split. Parts: 2.');
  assert.deepEqual([...finding.querySelectorAll('li')].map(n=>n.textContent),Array.from({length:10},(_,i)=>'ERP/А.bsl:'+(i+1)));
  assert.ok(finding.textContent.includes('Remaining sites · 1'));finding.querySelector('.finding-sites details').firstElementChild.click();
  assert.equal(d.getElementById('checks').querySelector('li').textContent,'All files parsed.');dom.window.close();
});
test('Method facts, groups, overload, objects, history and server API',()=>{
  const {dom,d,w}=open();[...d.querySelectorAll('.project-table tbody button')].find(n=>n.textContent==='Document.Заказ/Manager').click();const card=d.querySelector('.card');
  const brick=card.querySelector('.brick');brick.dispatchEvent(new w.MouseEvent('mouseover',{bubbles:true}));
  // The native tooltip exposes the facts independently of viewport coordinates.
  assert.ok(brick.title.includes('Document.Заказ/Manager.Итог(Val Флаг = Истина)'));
  for(const text of ['Regions: ПрограммныйИнтерфейс / Итоги','Visibility: public interface','Complexity: 7','Context: AtServer','Interceptor: Around','interceptor without ProceedWithCall'])assert.ok(brick.title.includes(text),text);
  assert.ok(card.querySelector('.god-marker').textContent.includes('lines 1200 (threshold > 1000), exports 20 (threshold ≥ 20), Cohesion 5 (threshold ≥ 5), Outgoing coupling 6 (threshold ≥ 4)'));
  expand(detail(card,'Caller groups'),w);assert.ok(card.textContent.includes('Exports: Document.Заказ/Manager.Итог · 1 / 20 (5.0%)'));
  assert.ok(card.textContent.includes('Catalog.Товары'));assert.ok(card.textContent.includes('Changes: 8, tasks: 3, wide commits: 25.0%'));
  [...d.querySelectorAll('.project-table tbody button')].find(n=>n.textContent==='Данные').click();assert.equal(card.querySelector('.server-api').textContent,'Server call: yes, privileged: yes, exported production entry points: 1.');assert.equal(card.querySelector('.god-marker'),null);assert.ok(card.textContent.includes('lines 50 (threshold > 1000)'));assert.ok(card.textContent.includes('exports 1 (threshold ≥ 20)'));dom.window.close();
});
test('Only the second declaration with the same name changed',()=>{
  const {dom,d,w}=open('diff');
  const others=expand(detail(d,'Other changed modules'),w);expand(detail(others,'Changed methods'),w);
  const after=[...d.querySelectorAll('.after-grid .brick')];assert.equal(after.length,2);
  assert.deepEqual(after.map(n=>[n.dataset.line,n.classList.contains('body-changed')]),[['3',false],['27',true]]);
  assert.deepEqual(after.map(n=>n.textContent),['1','2']);
  assert.equal(after.some(n=>n.className.includes('NaN')),false);
  const legends=[...d.querySelectorAll('.after-grid .swatch')].map(n=>n.title);assert.deepEqual(legends,['Продажи','Склад']);
  for(const [i,topic] of ['Продажи','Склад'].entries()){after[i].click();assert.ok(d.getElementById('tip').textContent.includes('Topic: '+topic));}
  const before=[...d.querySelectorAll('.before-box .brick')];assert.deepEqual(before.map(n=>n.classList.contains('body-changed')),[false,false]);dom.window.close();
});
test('Empty sections explain missing data without empty headings or tables',()=>{
  const {dom,d}=open('empty');assert.ok(d.getElementById('subsystems').textContent.includes('No own subsystems.'));
  assert.ok(d.getElementById('subsystems').textContent.includes('No architecture contracts configured.'));
  assert.ok(d.getElementById('history').textContent.includes('History disabled by --no-history.'));
  assert.ok(d.getElementById('boundaries').textContent.includes('No calls to internal methods of other modules.'));
  assert.equal(d.querySelector('.component-matrix'),null);assert.equal(d.getElementById('checks'),null);
  assert.equal([...d.querySelectorAll('h2,h3')].some(n=>['Containers','Suggested subsystems','Feature envy'].includes(n.textContent)),false);dom.window.close();
});
test('The embedded guide is complete and safe with unique anchors',()=>{
  const {dom,d}=open();const guide=d.getElementById('guide');

  assert.deepEqual([...guide.querySelectorAll('h1,h2,h3,h4,h5,h6')].map(n=>n.textContent),pages.guide_headings.map(s=>s.replace(/`|\*\*/g,'')));
  assert.equal(guide.querySelector('h1').textContent,'Understanding the metrics');
  assert.deepEqual([...guide.querySelectorAll('pre code')].map(n=>n.textContent.split('\n')[0]),pages.guide_code_first_lines);
  assert.ok(pages.guide_code_first_lines.includes('[[architecture.groups]]'));
  const ids=[...d.querySelectorAll('[id]')].map(n=>n.id);assert.equal(new Set(ids).size,ids.length);assert.equal(guide.querySelectorAll('script').length,0);dom.window.close();
});
test('Threshold boundaries and Cohesion for stateful modules',()=>{
  for(const [ce,color] of [[3,'ok'],[4,'mid'],[6,'mid'],[7,'bad']]) {
    const {dom,d}=open('full',r=>{r.head_metrics.modules[0].ce=ce;r.head_metrics.modules[0].instability=0.5;});
    const row=[...d.querySelectorAll('.project-table tbody tr')].find(n=>n.firstElementChild.textContent==='Document.Заказ/Manager');
    assert.equal(row.children[7].querySelector('.tl').className,'tl '+color);assert.equal(row.children[10].textContent,'0.50');dom.window.close();
  }
  for(const [value,color] of [[0,''],[1,'ok'],[2,'mid'],[3,'mid'],[4,'bad']]) for(const state of [false,true]) {
    const {dom,d}=open('full',r=>{r.head.modules[0].has_state=state;r.head_metrics.modules[0].lcom4=value;});
    const row=[...d.querySelectorAll('.project-table tbody tr')].find(n=>n.firstElementChild.textContent==='Document.Заказ/Manager');
    const cell=row.children[11];assert.equal(cell.textContent,value===0?'—':String(value));
    assert.equal(cell.querySelector('.tl')?.className??'',state&&color?'tl '+color:'');dom.window.close();
  }
  for(const [value,expected] of pages.instability) {
    const {dom,d}=open('full',r=>{r.head_metrics.modules[0].instability=value;});
    const row=[...d.querySelectorAll('.project-table tbody tr')].find(n=>n.firstElementChild.textContent==='Document.Заказ/Manager');
    assert.equal(row.children[10].textContent,expected,'Instability '+value);dom.window.close();
  }
  const {dom,d,w}=open('diff',r=>{r.base_metrics.modules[0].ce=3;});
  expand(detail(d,'Other changed modules'),w);expand(detail(d,'Changed methods'),w);
  assert.ok(d.querySelector('.after-grid .metrics').textContent.includes('6 ↑ worse (was 3)'));
  assert.ok(d.querySelector('.after-grid .metrics').textContent.includes('Cohesion 5 ='));dom.window.close();  const lower=open('diff',r=>{r.base_metrics.modules[0].ce=9;r.head.modules[0].has_state=false;r.base_metrics.modules[0].lcom4=3;});
  expand(detail(lower.d,'Other changed modules'),lower.w);expand(detail(lower.d,'Changed methods'),lower.w);
  const metrics=lower.d.querySelector('.after-grid .metrics');
  assert.ok(metrics.textContent.includes('6 ↓ better (was 9)'));assert.ok(metrics.textContent.includes('Cohesion 5 ↑ worse (was 3)'));
  assert.equal([...metrics.querySelectorAll('span')].find(n=>n.textContent.startsWith('Cohesion ')).querySelector('.tl'),null);lower.dom.window.close();

});
test('Compatibility classes, parameters and changes to export status',()=>{
  const {dom,d,w}=open('diff');const block=expand(detail(d,'Exported interface changes'),w);
  const rows=[...block.querySelectorAll('li')].map(n=>n.textContent);assert.equal(rows.length,3);
  assert.ok(rows[0].includes('Document.Заказ/Manager.Итог · signature changed · compatibility: incompatible, public method, declaration BEFORE: 20, AFTER: 27 · removed parameter Флаг (position 1)'));
  assert.ok(rows[1].includes('Данные.Создать · exported method added · compatibility: compatible'));
  assert.ok(rows[2].includes('Document.Заказ/Manager.Итог · no longer exported · compatibility: incompatible'));
  assert.equal(block.textContent.includes('undefined'),false);
  const removed=expand(detail(d,'Calls to removed targets'),w);
  assert.equal(removed.querySelector('li').textContent,'ERP/Б.bsl:8 Document.Заказ/Manager.Итог · module removed');dom.window.close();
});
test('Removed calls distinguish lost export status from method removal',()=>{
  for(const [kind,label] of [['method','method removed'],['export_removed','no longer exported']]) {
    const {dom,d,w}=open('diff',r=>{r.diff.removed_calls[0].kind=kind;});
    const removed=expand(detail(d,'Calls to removed targets'),w);
    assert.equal(removed.querySelector('li').textContent,`ERP/Б.bsl:8 Document.Заказ/Manager.Итог · ${label}`);dom.window.close();
  }
});
test('History ranking uses products, diff base, key tie-breaks and table sorting',()=>{
  for(const mode of ['full','diff']) {
    const {dom,d,w}=open(mode,r=>{r.history.modules[1].hotspot=true;r.history.modules[1].pain=true;r.head_metrics.modules[0].lines=90000;r.head_metrics.modules[0].ca_files=90000;});
    for(const title of ['Hotspots','Pain zone']) {
      const block=expand(detail(d.getElementById('history'),title),w);
      assert.ok(block.querySelector('li').textContent.startsWith('Данные: 4 changes'),mode+' '+title);
    }
    if(mode==='full') for(const title of ['Hotspot','Pain zone']){
      [...d.querySelectorAll('.sort')].find(n=>n.textContent===title).click();
      assert.equal(d.querySelector('.project-table tbody tr td').textContent,'Данные');
    }
    dom.window.close();
  }
  const {dom,d,w}=open('full',r=>{r.history.modules.forEach(m=>{m.hotspot=true;m.lines=100;m.commits=4;m.activity='4 changes, '+m.tasks+' tasks';m.pain=true;m.ca_files=2;});r.head.modules[1].label='Я';r.head.modules[0].label='А';});
  for(const title of ['Hotspots','Pain zone']) assert.ok(expand(detail(d.getElementById('history'),title),w).querySelector('li').textContent.startsWith('Я:'));
  dom.window.close();
});
test('Coverage without own subsystems or a matrix',()=>{
  const {dom,d}=open('empty',r=>Object.assign(r.components.coverage,{objects:12,objects_adopted_only:9,objects_none:3,modules:15}));
  const host=d.getElementById('subsystems');assert.ok(host.textContent.includes('No own subsystems.'));
  assert.ok(host.querySelector('.coverage').textContent.includes('0 / 12 (0.0%)'));
  assert.ok(host.textContent.includes('only in adopted subsystems: 9, outside subsystems: 3'));
  assert.equal(detail(host,'Component dependency matrix'),undefined);dom.window.close();
});
test('All hidden pairs appear separately with two decimal places for strength',()=>{
  const {dom,d,w}=open('full',r=>{const p=r.history.pairs[0];p.degree=0.5037;r.history.pairs.push({...p,same_family:true,shared:7},{...p,static_link:true,shared:8});});
  const hidden=expand(detail(d.getElementById('history'),'Strong pairs across families without a static link'),w);
  assert.equal(hidden.firstElementChild.textContent,'Strong pairs across families without a static link · 1');
  assert.deepEqual([...hidden.querySelectorAll('li')].map(n=>n.textContent),['Document.Заказ/Manager ↔ Данные: shared commits 3, strength 0.50, same family: no, same component: no, static link: no, hidden link']);
  const all=expand(detail(d.getElementById('history'),'Strong pairs ·'),w);assert.equal(all.querySelectorAll('li').length,3);dom.window.close();
});
test('A three-member cycle does not imply mutual edges',()=>{
  const {dom,d,w}=open('full',r=>{const c=r.components;c.components.push({...c.components[1],key:'ERP:Третий'});r.labels.components['ERP:Третий']='Третий';c.mutual=[];c.edges=[{...c.edges[0]}, {...c.edges[1],to:'ERP:Третий'},{...c.edges[1],from:'ERP:Третий'}];c.cycles=[['ERP:Продажи','ERP:Склад','ERP:Третий']];});
  const host=d.getElementById('subsystems'),block=expand(detail(host,'Component cycles'),w);
  assert.equal(block.querySelector('li').textContent,pages.component_label+', Склад, Третий');
  const matrix=expand(detail(host,'Component dependency matrix'),w);
  assert.equal(matrix.querySelectorAll('.mutual').length,0);assert.equal(matrix.querySelectorAll('.cycle').length,3);dom.window.close();
});
test('The last single-column matrix page wraps to the first',()=>{
  const {dom,d,w}=open('full',r=>{r.components.components=Array.from({length:31},(_,i)=>({...r.components.components[0],key:'K'+i}));for(let i=0;i<31;i++)r.labels.components['K'+i]='К'+i;});
  const block=expand(detail(d.getElementById('subsystems'),'Component dependency matrix'),w),next=[...block.querySelectorAll('button')].find(n=>n.textContent==='Next components');
  for(const [first,count] of [['К0',30],['К30',1],['К0',30],['К30',1]]){
    assert.equal(block.querySelector('thead th:nth-child(2)').textContent,first);assert.equal(block.querySelectorAll('thead th').length,count+1);next.click();
  }
  dom.window.close();
});
test('Overridable modules without cards have plain labels',()=>{
  const {dom,d,w}=open('diff');const block=expand(detail(d.getElementById('boundaries'),'Overridable modules'),w);
  assert.equal(block.querySelector('li').textContent,'Данные');assert.equal(block.querySelector('button.link'),null);dom.window.close();
});
test('Server API counts production common modules and duplicate export names',()=>{
  for(const [role,kind,count,summary] of pages.server_counts){
    assert.ok(summary.includes(`Server entry points: ${count}, modules: ${count>0?1:0}.`));
    const {dom,d}=open('full',r=>{r.head.modules[1].role=role;r.head.modules[1].kind=kind;});
    [...d.querySelectorAll('.project-table tbody button')].find(n=>n.textContent==='Данные').click();
    assert.equal(d.querySelector('.card .server-api').textContent,`Server call: yes, privileged: yes, exported production entry points: ${count}.`);dom.window.close();
  }
});
test('Cohesion scale matches the comment at configured thresholds',()=>{
  for(const [yellow,red,value,comment] of pages.cohesion){
    const {dom,d}=open('full',r=>{Object.assign(r.settings.effective.thresholds,{cohesion_yellow:yellow,cohesion_red:red});r.head_metrics.modules[0].lcom4=value;});
    const row=[...d.querySelectorAll('.project-table tbody tr')].find(n=>n.firstElementChild.textContent==='Document.Заказ/Manager'),cell=row.children[11];
    const color=comment.includes('🔴')?'bad':comment.includes('🟡')?'mid':comment.includes('🟢')?'ok':'';
    assert.equal(cell.querySelector('.tl')?.className??'',color?'tl '+color:'',comment);assert.equal(cell.textContent,String(value));dom.window.close();
  }
});
test('Neighbors use shared size and Outgoing coupling ratings and omit zero Cohesion',()=>{
  const {dom,d,w}=open('diff',r=>{const key=r.head.modules[0].key;Object.assign(r.base_metrics.modules[0],{lines:999,lcom4:0,ce:3});Object.assign(r.head_metrics.modules[0],{lines:1001,lcom4:0,ce:7});r.diff.metric_deltas[0].relation='neighbor';});
  const block=expand(detail(d,'Metric changes and neighbors'),w),row=block.querySelector('li');
  assert.ok(row.textContent.includes(' · neighbor · Lines: 1001 ↑ worse (was 999)'));assert.ok(row.textContent.includes('Outgoing coupling: 7 ↑ worse (was 3)'));assert.ok(row.textContent.includes('Cohesion: —'));
  assert.deepEqual([...row.querySelectorAll('.tl.bad')].map(n=>n.textContent),['1001 ↑ worse (was 999)','7 ↑ worse (was 3)']);dom.window.close();
});

test('Split topics distinguish document managers and matching names across projects',()=>{
  const {dom,d,w}=open('split_labels');
  const donor=d.querySelector('.before-box');assert.ok(donor);
  const labels=[...donor.querySelectorAll('.swatch')].map(n=>n.title);
  assert.deepEqual(labels,['ERP: Document.Заказ/Manager','Other: Document.Заказ/Manager']);
  for(const [i,expected] of labels.entries()) {donor.querySelectorAll('.brick')[i].click();assert.ok(d.getElementById('tip').textContent.includes('Topic: '+expected));}
  donor.querySelector('h3 button').click();
  assert.equal(d.querySelector('.card').textContent.includes('Document.Заказ/ManagerModule'),false);
  dom.window.close();
});

test('Base line rankings ignore renamed head keys',()=>{
  const {dom,d,w}=open('full',r=>{const [a,b]=r.history.modules.map(m=>m.module);r.diff={modules_renamed:[{from:a,to:b},{from:b,to:a}],metric_deltas:[],modules_split:[]};r.history.modules.forEach(m=>{m.hotspot=true;m.pain=true;});});
  for(const title of ['Hotspots','Pain zone']) assert.ok(expand(detail(d.getElementById('history'),title),w).querySelector('li').textContent.startsWith('Данные: 4 changes'));
  dom.window.close();
});
test('Compare u32 products beyond Number precision',()=>{
  const {dom,d,w}=open('full',r=>{Object.assign(r.history.modules[0],{commits:4294967294,activity:'4294967294 changes, 3 tasks',lines:4294967294,hotspot:true});Object.assign(r.history.modules[1],{commits:4294967295,activity:'4294967295 changes, 1 task',lines:4294967293,hotspot:true});});
  assert.ok(expand(detail(d.getElementById('history'),'Hotspots'),w).querySelector('li').textContent.startsWith('Document.Заказ/Manager: 4294967294 changes'));
  dom.window.close();
});


test('Missing history leaves markers unset',()=>{
  const {dom,d}=open('full',r=>{r.history=null;r.history_note='History disabled.';});
  assert.ok(d.getElementById('history').textContent.includes('History disabled.'));
  for(const row of d.querySelectorAll('.project-table tbody tr')) assert.deepEqual([row.children[16].textContent,row.children[17].textContent],['—','—']);
  dom.window.close();
});
console.log('sections DOM passed: '+passed);
