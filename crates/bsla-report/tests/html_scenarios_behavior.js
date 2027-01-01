const assert=require('node:assert/strict');
const fs=require('node:fs');
const {JSDOM,VirtualConsole,requestInterceptor}=require(process.env.BSLA_HTML_JSDOM);
const pages=JSON.parse(fs.readFileSync(0,'utf8'));
let passed=0;
function open(mode='full',mutate=()=>{}) {
 const errors=[],requests=[],vc=new VirtualConsole();vc.on('jsdomError',e=>errors.push(e.message));
 const html=pages[mode].replace('const R = unpackPage(JSON.parse(document.getElementById("report").textContent));','const R = unpackPage(JSON.parse(document.getElementById("report").textContent));window.__mutate(R);');
 const resources=requestInterceptor ? {interceptors:[requestInterceptor(request=>{requests.push(request.url);return Promise.resolve(new Response('',{status:404}));})]} : undefined;
 const dom=new JSDOM(html,{runScripts:'dangerously',resources,virtualConsole:vc,beforeParse(w){w.__mutate=r=>{w.__page=r;mutate(r);};w.HTMLElement.prototype.scrollIntoView=()=>{};w.requestAnimationFrame=fn=>fn();}});
 assert.deepEqual(errors,[]);assert.deepEqual(requests,[]);return {dom,d:dom.window.document,w:dom.window,errors};
}
function expand(n,w){assert.ok(n,'missing section');n.open=true;n.dispatchEvent(new w.Event('toggle'));return n;}
function detail(host,title){return [...host.querySelectorAll('details')].find(n=>n.firstElementChild.textContent.startsWith(title));}
function test(label,run){if(pages.only && !label.startsWith(pages.only))return;try{run();passed++;console.log('OK '+label);}catch(e){console.error(label+': '+e.stack);process.exitCode=1;}}
function rows(host){return [...host.querySelectorAll(':scope > div > ul > li')];}
function card(d,label){[...d.querySelectorAll('.project-table tbody button')].find(b=>b.textContent===label).click();return d.querySelector('.card');}
test('component parts: membership, mixed flag, dump flag and independent share',()=>{
 const {dom,d,w}=open(),host=d.getElementById('subsystems');
 const block=detail(host,'Component parts');assert.equal(block.querySelectorAll('.component-part').length,0);
 expand(block,w);const parts=[...block.querySelectorAll('article')];assert.equal(parts.length,4);
 assert.equal(parts[0].querySelector('h3').textContent,pages.labels.component);
 assert.equal(parts[0].querySelector('.quality-markers').textContent,'Mixed subsystem: yes. High module share: yes. Share: 62.5%.');
 assert.deepEqual([...parts[0].querySelectorAll('.component-part')].map(n=>[...n.querySelectorAll('li')].map(i=>i.textContent)),[['Document.Заказ','Document.Данные'],['Catalog.Товар']]);
 assert.deepEqual(parts.map(n=>n.querySelector('h3').textContent),['Продажи','Смешанный','Большой','Склад']);
 assert.equal(parts[1].querySelector('.quality-markers').textContent,'Mixed subsystem: yes. High module share: no. Share: 20.0%.');assert.equal(parts[3].querySelector('.quality-markers').textContent,'Mixed subsystem: no. High module share: no. Share: 12.5%.');
 assert.equal(parts[2].querySelector('.quality-markers').textContent,'Mixed subsystem: no. High module share: yes. Share: 40.0%.');dom.window.close();
});
test('containers: direct objects and own share',()=>{
 const {dom,d,w}=open();const block=expand(detail(d,'Containers'),w);
 assert.equal(block.querySelector('h3').textContent,'Общее');
 assert.equal(block.querySelector('p').textContent,'Objects only in this container: 1. Module share: 37.5%. High module share: no.');
 assert.deepEqual([...block.querySelectorAll('li li')].map(n=>n.textContent),[pages.labels.object]);dom.window.close();
});
test('placement hints: existing, suggested and no clear candidate',()=>{
 const {dom,d,w}=open();const block=expand(detail(d,'Objects without components'),w);
 assert.deepEqual([...block.querySelectorAll('.unplaced-object')].map(n=>n.textContent),[
 'Document.Заказ · containers only: Общее. Add to subsystem Продажи. Related sites: 7, basis: '+pages.placement_words.name+'.',
 'Catalog.Товар · adopted subsystems only. Suggested subsystem Заплаты. Related sites: 2, basis: '+pages.placement_words.group+'.',
 'Catalog.Склад · outside subsystems. No clear candidate. Choose a subsystem based on the purpose of the object.'
 ]);dom.window.close();
});
test('suggestions: both bases, membership, evidence and current placement',()=>{
 const {dom,d,w}=open();const block=expand(detail(d,'Suggested subsystems'),w),items=[...block.querySelectorAll('article')];
 assert.deepEqual(items.map(n=>n.querySelector('h3').textContent),['Заплаты','Расчёты']);
 assert.equal(items[0].querySelector('p').textContent,'Basis: shared name stem. Shared callers: 3, internal sites: 11, objects: 2.');
 assert.deepEqual([...items[0].querySelectorAll('li')].map(n=>n.textContent),['Document.Заказ','Catalog.Товар']);
 assert.equal(items[0].lastChild.textContent,'Current components: Продажи');
 assert.equal(items[1].querySelector('p').textContent,'Basis: mutual calls. Shared callers: 0, internal sites: 5, objects: 1.');
 assert.equal(items[1].lastChild.textContent,'Objects in this group have no components yet.');dom.window.close();
});
test('CCP: share, component pairs, family, common component and missing placement',()=>{
 const {dom,d,w}=open();const host=d.getElementById('history');
 assert.equal(host.querySelector('.ccp-share').textContent,'Co-changes within a component or family: 25.0%.');
 const pairs=expand(detail(host,'Strong subsystem pairs'),w);assert.deepEqual(rows(pairs).map(n=>n.textContent),['Продажи ↔ Склад: shared commits 6, strength 0.75']);
 const all=expand(detail(host,'Strong pairs ·'),w);assert.equal(rows(all).length,4);assert.ok(rows(all)[1].textContent.includes('same component: yes'));
 const between=expand(detail(host,'Strong module pairs across components'),w);assert.equal(rows(between).length,1);assert.ok(rows(between)[0].textContent.includes('shared commits 5, strength 0.63'));
 const unplaced=expand(detail(host,'Strong module pairs with at least one unplaced object'),w);assert.equal(rows(unplaced).length,1);assert.ok(rows(unplaced)[0].textContent.includes('shared commits 4'));dom.window.close();
});
test('method: feature envy location, shotgun surgery metrics, roles and duplicate internal sites',()=>{
 const {dom,d}=open();const box=card(d,'Document.Заказ/Manager');const bricks=[...box.querySelectorAll('.brick')];
 const first=bricks.find(n=>n.dataset.line==='3'),second=bricks.find(n=>n.dataset.line==='20');
 assert.equal(first.title.includes('Feature envy:'),false);assert.ok(second.title.includes('Feature envy: '+pages.labels.method+' (line 20) → Document.Данные/Manager: sites 6, internal 1'));
 for(const b of [first,second])assert.ok(b.title.includes('Shotgun surgery: caller modules 2, wide commits: 25.0%'));
 dom.window.close();
 const absent=open('full',r=>{r.history=null;r.history_note='History disabled in settings.';});
 assert.ok(card(absent.d,'Document.Заказ/Manager').querySelector('.brick').title.includes('wide commits: history unavailable'));absent.dom.window.close();
});
test('complexity: match moved declarations and omit comparisons for new methods',()=>{
 const {dom,d,w}=open('diff');
 for(const title of ['Other changed modules','Changed methods'])expand(detail(d,title),w);
 const after=[...d.querySelectorAll('.after-grid .mbox')].find(n=>n.dataset.module==='ERP:Document.Заказ/ManagerModule');
 assert.equal(after.querySelector('[data-line="3"]').title.includes('(was'),false);
 assert.ok(after.querySelector('[data-line="20"]').title.includes('Complexity: 25 (was 21, change +4)'));
 const before=[...d.querySelectorAll('.before-box .mbox')].find(n=>n.dataset.module==='ERP:Document.Заказ/ManagerModule');
 assert.equal(before.querySelector('[data-line="18"]').title.includes('(was'),false);dom.window.close();
});
test('overloaded: include test modules without extra findings',()=>{
 const {dom,d,w}=open();const block=expand(detail(d,'Overloaded modules'),w);
 assert.equal(rows(block).length,3);assert.ok(rows(block)[2].textContent.includes('Document.Тест/Manager · tests'));assert.equal(d.querySelectorAll('.finding').length,0);dom.window.close();
});
test('empty data: reasons for missing sections and history',()=>{
 const {dom,d}=open('empty');const text=d.getElementById('subsystems').textContent;
 for(const reason of ['No components to partition.','No own containers.','All required objects have components or are excluded by settings.','No groups qualify for new subsystems.'])assert.ok(text.includes(reason),reason);
 assert.equal(d.getElementById('subsystems').querySelectorAll('details').length,0);
 assert.ok(d.getElementById('history').textContent.includes('History disabled in settings.'));
 assert.ok(d.getElementById('reference').textContent.includes('No exported declarations.'));dom.window.close();
 const nullShare=open('full',r=>{r.history.ccp_inside_share=null;r.history.component_pairs=[];});
 assert.equal(nullShare.d.querySelector('.ccp-share').textContent,'Co-changes within a component or family: no strong pairs across objects.');
 assert.ok(nullShare.d.getElementById('history').textContent.includes('No strong subsystem pairs in this window.'));nullShare.dom.window.close();
});
test('large lists: lazy expansion in batches of 100, 100 and 5',()=>{
 const {dom,d,w}=open('paged'),block=detail(d,'Objects without components');
 assert.equal(block.querySelectorAll('.unplaced-object').length,0);expand(block,w);
 const more=block.querySelector('button');assert.equal(block.querySelectorAll('.unplaced-object').length,100);more.click();assert.equal(block.querySelectorAll('.unplaced-object').length,200);more.click();assert.equal(block.querySelectorAll('.unplaced-object').length,205);assert.equal(more.hidden,true);assert.ok(block.textContent.includes('Catalog.Объект204'));
 const parts=expand(detail(d,'Component parts'),w),part=parts.querySelector('.component-part');assert.equal(part.querySelectorAll('li').length,100);part.querySelector('button').click();part.querySelector('button').click();assert.equal(part.querySelectorAll('li').length,205);dom.window.close();
});
test('label guard: sections use LabelContext labels',()=>{
 const {dom,d,w}=open();for(const title of ['Component parts','Containers','Objects without components','Suggested subsystems','Strong subsystem pairs'])expand(detail(d,title),w);
 const text=[d.getElementById('subsystems'),d.getElementById('history')].map(n=>n.textContent).join(' ');
 for(const forbidden of ['ERP:Catalog.','CommonModule.','ManagerModule','ERP:Продажи','ERP:Document.','undefined'])assert.equal(text.includes(forbidden),false,forbidden);
 assert.ok(text.includes(pages.labels.object));assert.ok(text.includes(pages.labels.component));dom.window.close();
});
console.log(`${passed} DOM scenarios passed`);
test('linked summaries: every truncated list has a complete map section',()=>{
 const {dom,d,w}=open('summary');
 checkSummaryLists(d,w);
 // The entry without hints shows up to three names in label order. Check the remainder against all map entries.
 const bareBlock=pages.summary_links.find(b=>b.split('\n').includes('Objects without components:'));
 const bareRecord=bareBlock.split('\n').find(line=>line.startsWith('- no clear candidate. Choose a subsystem based on the purpose of the object: '));
 const bareNames=[...bareRecord.matchAll(/`([^`]+)`/g)].map(m=>m[1]);
 const bareRest=Number(/ and (\d+) more\.$/.exec(bareRecord)[1]);
 const bareOnMap=rows(expand(detail(d,'Objects without components'),w)).map(n=>n.textContent).filter(t=>t.includes('No clear candidate'));
 assert.equal(bareOnMap.length,6);
 assert.deepEqual(bareNames,['Проверка03','Проверка07','Проверка11']);
 assert.equal(bareNames.length+bareRest,bareOnMap.length);
 for(const name of bareNames)assert.ok(bareOnMap.some(t=>t.startsWith(name+' · ')),name);
 assert.equal(d.querySelectorAll('.project-table tbody tr').length,26);
 assert.throws(()=>checkSummaryLists(d,w,[...pages.summary_links,'New summary: and 1 more - see the full architecture map.']),/New summary/);
 // Resolve each reference in a block using its own list heading.
 const reference=pages.summary_links.find(b=>b.startsWith('Reference metrics:'));
 assert.deepEqual(checkSummaryLists(d,w,[reference],false).map(([,prefix])=>prefix),['Feature envy candidates:','Call depth:','Client methods with server calls:','Modules with the Server call flag:']);
 const history=pages.summary_links.find(b=>b.includes('\nHotspots ('));
 assert.deepEqual(checkSummaryLists(d,w,[history],false).map(([,prefix])=>prefix),['Hotspots (','Pain zone (','Strong pairs across families without a static link (','Most distinct tasks (']);
 // Reject an unknown list even inside a known block.
 const extended=reference.replace('\nCall depth:','\nNew list:\n- `Проверка00`\n- and 3 more - see the full architecture map\nCall depth:');
 assert.throws(()=>checkSummaryLists(d,w,[extended],false),/Missing section for summary: New list:/);
 // Equal lengths can hide different members. The same names occur in other sections.
 const wrong=open('summary',r=>{r.history.component_pairs=r.history.component_pairs.map(()=>({...r.history.component_pairs[0]}));});
 assert.throws(()=>checkSummaryLists(wrong.d,wrong.w),/Strong subsystem pairs/);wrong.dom.window.close();
 dom.window.close();
});
test('Empty parts and containers omit user and basis headings',()=>{
 const {dom,d,w}=open('full',r=>{r.components.components[0].groups=[];r.components.containers[0].direct_objects=[];});
 const parts=expand(detail(d,'Component parts'),w);assert.ok(parts.textContent.includes('No objects with modules to partition.'));
 assert.equal(parts.querySelectorAll('.group-users').length,0);
 const container=expand(detail(d,'Containers'),w);assert.ok(container.textContent.includes('No objects assigned only to this container.'));
 // Each hint must have exactly one basis. Objects without hints have none.
 const hints=[...expand(detail(d,'Objects without components'),w).querySelectorAll('.unplaced-object')];
 assert.deepEqual(hints.map(n=>n.textContent.split('basis:').length-1),[1,1,0]);
 assert.ok(hints[2].textContent.includes('No clear candidate'));dom.window.close();
});
test('part users and hint basis in a typed report',()=>{
 const {dom,d,w}=open('placement');const parts=expand(detail(d,'Component parts'),w);
 const article=key=>parts.querySelector(`article[data-component="${key}"]`);
 const users=key=>[...article(key).querySelectorAll('.component-part')].map(n=>[...n.querySelectorAll('.group-users li')].map(i=>i.textContent));
 // LabelContext also resolves subsystems that appear only as users.
 assert.deepEqual(users('ERP:Продажи'),[['Учёт: sites 9','Склад: sites 4'],['Закупки: sites 2']]);
 assert.deepEqual(users('ERP:Смешанный'),[['Учёт: sites 3'],['Закупки: sites 5']]);
 assert.equal(article('ERP:Смешанный').querySelector('.separate-users').textContent,'Different subsystems use different parts. Consider separating them.');
 assert.equal(article('ERP:Продажи').querySelector('.separate-users'),null);
 assert.equal(parts.textContent.includes('No subsystem specified'),false);
 const hints=[...expand(detail(d,'Objects without components'),w).querySelectorAll('.unplaced-object')].map(n=>n.textContent);
 assert.deepEqual(hints,[
  'Document.Заказ · containers only: Общее. Add to subsystem Продажи. Related sites: 7, basis: '+pages.placement_words.name+'.',
  'Catalog.Товар · adopted subsystems only. Suggested subsystem Заплаты. Related sites: 2, basis: '+pages.placement_words.group+'.',
  'Catalog.Склад · outside subsystems. No clear candidate. Choose a subsystem based on the purpose of the object.',
  'Catalog.Касса · outside subsystems. Add to subsystem Склад. Related sites: 6, basis: '+pages.placement_words.mutual+'.'
 ]);
 assert.deepEqual(Array.from(w.__page.components.unplaced,o=>o.hint?.basis??null),['name','group',null,'mutual']);dom.window.close();
});
test('rounding: exact halves agree with the MR comment',()=>{
 const {dom,d,w}=open('halves'),e=pages.halves_expected;
 assert.ok(d.querySelector('.coverage').textContent.includes(`23 / 80 (${e.coverage})`));
 assert.ok(d.querySelector('.history-window').textContent.includes(`without a task number: ${e.without_task}.`));
 const pairs=expand(detail(d.getElementById('history'),'Strong subsystem pairs'),w);assert.deepEqual(rows(pairs).map(n=>n.textContent),[`Продажи ↔ Склад: shared commits 6, strength ${e.degree}`]);
 const all=expand(detail(d.getElementById('history'),'Strong pairs ·'),w);assert.ok(rows(all)[0].textContent.includes(`strength ${e.degree},`));
 const parts=expand(detail(d,'Component parts'),w);assert.ok(parts.querySelector('article[data-component="ERP:Продажи"] .quality-markers').textContent.endsWith(`Share: ${e.share}.`));
 // Compare map helpers with bsla-core over a range of values.
 const wrong=[];
 for(const [kind,a,b,expected] of pages.rounding_cases) {
  const actual=kind==='d' ? w.formatDecimal(a,b) : kind==='s' ? w.formatShare(a) : w.formatRatio(a,b);
  if(actual!==expected)wrong.push([kind,a,b,expected,actual]);
 }
 assert.deepEqual(wrong.slice(0,5),[]);assert.ok(pages.rounding_cases.length>10000);dom.window.close();
});
test('no-subsystem finding: object module and shortened text',()=>{
 for(const mode of ['no_subsystem','no_subsystem_diff']) {
  const {dom,d,w}=open(mode);revealAll(d,w);
  const item=d.querySelector('article.finding[data-rule="no-subsystem"]');assert.ok(item,mode);
  assert.equal(item.querySelector('.finding-module').textContent,pages.labels.module,mode);
  // Render the quoted name as code and preserve the surrounding text.
  const message=item.querySelector('p:not(.finding-module)');
  // Keep the ellipsis on the map and the full reference in the report.
  assert.ok(pages.no_subsystem_message.endsWith('... - see the full architecture map'));
  assert.equal(message.textContent,pages.no_subsystem_message.replace(/`/g,'').replace(' - see the full architecture map',''),mode);
  assert.ok(message.textContent.endsWith('...'),mode);
  assert.deepEqual([...message.querySelectorAll('code')].map(n=>n.textContent),['Document.Заказ'],mode);
  assert.doesNotMatch(item.textContent,/null|undefined|see the full architecture map/);dom.window.close();
 }
});
test('Keep remaining counts without linking the map to itself',()=>{
 for(const mode of ['reference_words','reference_words_diff']) {
  const {dom,d,w}=open(mode);revealAll(d,w);
  const shortened=d.querySelector('article.finding[data-rule="unused-export"]');assert.ok(shortened,mode);
  assert.equal(shortened.querySelector('h3').textContent,'Rules: `А` and 2 more (unused-export)',mode);
  assert.equal(shortened.querySelector('p:not(.finding-module):not(.advice)').textContent,'New calls: А, Б, В and 7 more',mode);
  assert.equal(shortened.querySelector('.advice').textContent,'What to do: Check call sites: А and 3 more',mode);
  const plain=d.querySelector('article.finding[data-rule="ce"]');assert.ok(plain,mode);
  assert.equal(plain.querySelector('h3').textContent,'Coupling increased (ce)',mode);
  assert.equal(plain.querySelector('p:not(.finding-module):not(.advice)').textContent,'New calls: А, Б; and another word.',mode);
  assert.equal(plain.querySelector('.advice').textContent,'What to do: Check: А.',mode);
  assert.doesNotMatch(d.body.textContent,/see the full architecture map/,mode);dom.window.close();
 }
});
test('No sample page refers to the map itself',()=>{
 const words='see the full architecture map';let checked=0;
 const strings=(value,found=[])=>{if(typeof value==='string')found.push(value);else if(value&&typeof value==='object')Object.values(value).forEach(v=>strings(v,found));return found;};
 for(const [mode,html] of Object.entries(pages)) {
  if(typeof html!=='string'||!html.startsWith('<!doctype html>'))continue;
  const {dom,d,w}=open(mode);revealAll(d,w);
  assert.ok(!d.documentElement.textContent.includes(words),mode+': page text');
  assert.deepEqual(strings(w.__page).filter(s=>s.includes(words)),[],mode+': page data');
  checked++;dom.window.close();
 }
 assert.ok(checked>=10,String(checked));
});
test('placement details: part users and hint bases without empty blocks',()=>{
 const {dom,d,w}=open('full',r=>{
   r.components.components[0].group_users=[[{component:'ERP:Склад',sites:9}],[]];
   r.components.unplaced[0].hint.basis='name';r.components.unplaced[1].hint.basis='group';
 });
 const parts=expand(detail(d,'Component parts'),w);assert.deepEqual([...parts.querySelectorAll('.group-users li')].map(n=>n.textContent),['Склад: sites 9']);
 const hints=expand(detail(d,'Objects without components'),w);assert.ok(hints.textContent.includes('basis: by name'));assert.ok(hints.textContent.includes('basis: belongs to the suggested group'));dom.window.close();
 const mutual=open('full',r=>{r.components.unplaced[0].hint.basis='mutual';});const block=expand(detail(mutual.d,'Objects without components'),mutual.w);assert.ok(block.textContent.includes('basis: by mutual calls'));mutual.dom.window.close();
});
console.log(`${passed} DOM scenarios passed`);
test('comparison chain: full path outside scope without unrelated methods or metrics',()=>{
 const {dom,d,w}=open('scope');const block=expand(detail(d.getElementById('reference'),'Chain depth'),w);
 assert.deepEqual(rows(block).map(n=>n.textContent),['Document.Заказ/Manager: depth 2, chain: Document.Заказ/Manager → Document.Данные/Manager → Document.Тест/Manager']);dom.window.close();
});
test('large lists: build method tables in batches',()=>{
 const {dom,d}=open('paged');const box=card(d,'Document.Заказ/Manager'),table=box.querySelector('.method-table');
 assert.equal(table.querySelectorAll('tbody tr').length,100);table.querySelector(':scope > button').click();assert.equal(table.querySelectorAll('tbody tr').length,200);table.querySelector(':scope > button').click();assert.equal(table.querySelectorAll('tbody tr').length,205);assert.equal(table.querySelector(':scope > button').hidden,true);const bricks=box.querySelector('.mbox');assert.equal(bricks.querySelectorAll('.brick').length,100);const more=[...bricks.querySelectorAll('button')].find(b=>b.textContent==='Show more methods');more.click();assert.equal(bricks.querySelectorAll('.brick').length,200);more.click();assert.equal(bricks.querySelectorAll('.brick').length,205);assert.equal(more.hidden,true);assert.equal(bricks.querySelectorAll('.brick')[204].dataset.line,'205');assert.ok(table.textContent.includes('Document.Заказ/Manager.Метод204'));dom.window.close();
});
test('Labels across two projects use consistent prefixes and translations',()=>{
 const {dom,d,w}=open('multi');for(const title of ['Component parts','Containers','Objects without components','Suggested subsystems'])expand(detail(d,title),w);
 const host=d.getElementById('subsystems');assert.ok(host.textContent.includes('ERP: Document.Заказ'));assert.ok(host.textContent.includes('ERP: Продажи'));assert.ok(host.textContent.includes('Suggested subsystem ERP: Заплаты'));assert.ok(host.textContent.includes('ERP: Общее'));
 for(const bad of ['ERP:Document.','ERP:Продажи','ManagerModule'])assert.equal(host.textContent.includes(bad),false);dom.window.close();
});
test('Packed data keeps records independent and omits unused comparison data',()=>{
 const {dom,w}=open('scope');const r=w.__page;
 assert.equal(r.head.modules.length,1);assert.equal(r.head_metrics.modules.length,1);
 assert.deepEqual(Object.keys(r.head_metrics.chain_next).sort(),['ERP:Document.Данные/ManagerModule','ERP:Document.Тест/ManagerModule']);
 assert.equal(r.diff.methods_renamed,undefined);
 r.head.modules[0].methods[0].name='ИзмененоТолькоВГолове';assert.equal(r.base.modules[0].methods[0].name,'Рассчитать');dom.window.close();
});
console.log(`${passed} DOM scenarios passed`);
test('method: by-name references, duplicate sites, tests and local calls',()=>{
 const {dom,d}=open('full',r=>{r.head.edges[2].kind='by_name';});
 for(const b of card(d,'Document.Заказ/Manager').querySelectorAll('.brick'))assert.ok(b.title.includes('caller modules 2,'));
 dom.window.close();
});
console.log(`${passed} DOM scenarios passed`);
test('card numbers: export usage with a decimal point and one decimal place',()=>{
 const {dom,d,w}=open('full',r=>{r.settings.effective.thresholds.sdp_gap=0.125;r.settings.deviations=[{key:'thresholds.sdp_gap',default:'0.1',value:'0.125'}];});const box=card(d,'Document.Заказ/Manager');assert.ok(box.textContent.includes('exports used: 1 / 3 (33.3%)'));assert.equal(box.textContent.includes('33,3%'),false);const settings=expand(detail(d,'Effective settings'),w);const row=[...settings.querySelectorAll('tr')].find(n=>n.firstElementChild.textContent==='thresholds.sdp_gap');assert.equal(row.lastElementChild.textContent,'0.125');const deviations=expand(detail(d,'Non-default settings'),w);assert.deepEqual(rows(deviations).map(n=>n.textContent),['thresholds.sdp_gap: 0.1 → 0.125']);dom.window.close();
});
console.log(`${passed} DOM scenarios passed`);
function checkSummaryLists(d,w,links=pages.summary_links,requireAll=true) {
 const ids=Array.from({length:26},(_,i)=>String(i).padStart(2,'0'));
 const module=i=>'Проверка'+i,component=i=>'Подсистема'+i;
 const next=i=>String((Number(i)+1)%26).padStart(2,'0');
 const partner=i=>String((Number(i)+2)%26).padStart(2,'0');
 const specs=[
 ['Feature envy candidates',ids.map(i=>`${module(i)}.Рассчитать (line 3) → ${module(next(i))}: sites 6, internal 1`)],
 ['Chain depth',[...ids].reverse().map(i=>`${module(i)}: depth ${Number(i)}, chain: ${module(i)}`)],
 ['Server calls',ids.map(i=>`${module(i)}.Рассчитать (line 3): server calls 4, in loops 1`)],
 ['Server call forwarding',ids.map(i=>`${module(i)}: lines 1200, server entry points forwarding calls 0 / 1 (0.0%)`)],
 ['Component parts',ids.map(component),n=>n.querySelector('h3').textContent],
 ['Suggested subsystems',ids.map(i=>'Предложение'+i),n=>n.querySelector('h3').textContent],
 ['Mutual dependencies',ids.map(i=>`${component(i)} ↔ ${component(next(i))}`)],
 ['Component cycles',ids.map(i=>`${component(i)}, ${component(next(i))}`)],
 ['Strong module pairs with at least one unplaced object',ids.filter(i=>Number(i)%2===1).map(i=>`${module(i)} ↔ ${module(partner(i))}: shared commits 5, strength 0.50, same family: no, same component: no, static link: no, hidden link`)],
 ['Contract violations',ids.map(i=>`Договор${i}: forbidden direction: Источник must not call Назначение (call from ${module(i)} to ${module(next(i))})`),n=>n.firstElementChild.firstChild.textContent],
 ['Exports outside interface regions',ids.map(i=>`${module(i)}.Рассчитать · ERP/Проверка${i}.bsl:3`),n=>n.querySelector('li').textContent],
 ['Interceptors: Around',ids.map(i=>`${module(i)}.Рассчитать · ERP/Проверка${i}.bsl:3 · target: ${module(i)}.Исходный · interceptor without ProceedWithCall`)],
 ...['Hotspots','Pain zone','Tasks per module'].map(title=>[title,ids.map(i=>`${module(i)}: 10 changes, 3 tasks, wide commits 0.0%, hotspot, pain zone`)]),
 ['Strong pairs across families without a static link',ids.map(i=>`${module(i)} ↔ ${module(partner(i))}: shared commits 5, strength 0.50, same family: no, same component: no, static link: no, hidden link`)],
 ['Strong subsystem pairs',ids.map(i=>`${component(i)} ↔ ${component(next(i))}: shared commits 5, strength 0.50`)],
 ['Strong module pairs across components',ids.filter(i=>Number(i)%2===0).map(i=>`${module(i)} ↔ ${module(partner(i))}: shared commits 5, strength 0.50, same family: no, same component: no, static link: no, hidden link`)],
 // Check overload and placement summaries.
 ['Overloaded modules',ids.map(i=>`${module(i)}: lines 1200, exports 1, Cohesion 0, Outgoing coupling 6`)],
 // Odd objects are outside subsystems. Every fourth object starting at one has a name hint with four sites.
 ['Objects without components',ids.filter(i=>Number(i)%2===1).map(i=>Number(i)%4===1 ? `${module(i)} · outside subsystems. Add to subsystem ${component(next(i))}. Related sites: 4, basis: by name.` : `${module(i)} · outside subsystems. No clear candidate. Choose a subsystem based on the purpose of the object.`)],
 ['Part users',ids.flatMap(i=>[`${component(i)}: part 1: ${component(next(i))}: sites 3`,`${component(i)}: part 2: ${component(partner(i))}: sites 2`]),
  n=>[...n.querySelectorAll('.component-part')].flatMap((p,k)=>{const u=[...p.querySelectorAll('.group-users li')].map(i=>i.textContent);return u.length ? [`${n.querySelector('h3').textContent}: part ${k+1}: ${u.join(', ')}`] : [];}),'Component parts'],
 ['Separating parts',ids.map(component),n=>n.querySelector('.separate-users')?.textContent==='Different subsystems use different parts. Consider separating them.' ? [n.querySelector('h3').textContent] : [],'Component parts']
 ];
 // Match each link to its list heading. An unknown heading must fail even inside a known summary.
 const correspondence=[
  ['Module metrics:',['Module table']],
  ['Exports outside the interface by module:',['Exports outside interface regions']],
  ['Complete overrides of standard behavior:',['Interceptors: Around']],
  ['Overloaded production modules:',['Overloaded modules']],
  ['Server interfaces:',['Server call forwarding']],
  ['Feature envy candidates:',['Feature envy candidates']],
  ['Call depth:',['Chain depth']],
  ['Client methods with server calls:',['Server calls']],
  ['Modules with the Server call flag:',['Server call forwarding']],
  ['Hotspots (',['Hotspots']],
  ['Pain zone (',['Pain zone']],
  ['Strong pairs across families without a static link (',['Strong pairs across families without a static link']],
  ['Most distinct tasks (',['Tasks per module']],
  ['Mutual subsystem dependencies:',['Mutual dependencies']],
  ['Subsystem cycles:',['Component cycles']],
  ['Contract violations:',['Contract violations']],
  ['Mixed subsystem:',['Component parts']],
  ['High module share:',['Component parts']],
  ['Suggestion:',['Suggested subsystems']],
  ['Part users:',['Part users']],
  ['Separating parts:',['Separating parts']],
  ['Objects without components:',['Objects without components']],
  ['Strong subsystem pairs:',['Strong subsystem pairs']],
  ['Strong module pairs across components:',['Strong module pairs across components']],
  ['Strong module pairs with at least one unplaced object:',['Strong module pairs with at least one unplaced object']]
 ];
 const checked=new Set(),matches=[];let referrals=0;
 for(const block of links) {
  // A non-list line ends the current list unless it reports the remainder.
  let heading=null,shown=0;
  for(const line of block.split('\n')) {
   const record=line.startsWith('- ');
   const remainder=record&&/^- [aA]nd \d+ more\b/.test(line)||/^[aA]nd \d+ more\b/.test(line)||line.startsWith('Full details in JSON');
   if(!record&&!remainder) {heading=line.endsWith(':') ? line : null;shown=0;}
   if(!line.includes('architecture map')) {if(record)shown++;continue;}
   referrals++;
   const context=(record||remainder)&&heading!==null ? heading : line;
   const match=correspondence.find(([prefix])=>context.startsWith(prefix));
   assert.ok(match,'Missing section for summary: '+context+'\n'+line);
   checked.add(match[0]);matches.push([context,match[0]]);
   for(const title of match[1]) {
    if(title==='Module table') {assert.equal(d.querySelectorAll('.project-table tbody tr').length,26);assert.ok(26>shown);continue;}
    const spec=specs.find(([name])=>name===title);assert.ok(spec,title);
    const [,expected,read=n=>n.textContent,sectionTitle=title]=spec;
    const section=detail(d,sectionTitle);assert.ok(section,sectionTitle+' for '+context);expand(section,w);
    for(const nested of [...section.querySelectorAll('details')])expand(nested,w);
    assert.deepEqual(rows(section).map(read).flat(),expected,title);
    assert.ok(shown>0&&expected.length>shown,title+': list must be longer than summary ('+shown+')');
   }
  }
 }
 assert.ok(referrals>0,'sample produced no map references');
 // The full sample must exercise every mapping.
 if(requireAll)for(const [prefix] of correspondence)assert.ok(checked.has(prefix),prefix);
 return matches;
}
test('reference lists: production role, nonzero calls and own server modules',()=>{
 const {dom,d,w}=open('summary',r=>{
  r.head.modules[0].role='test';r.head.modules[1].belonging='adopted';
  r.head_metrics.modules[2].server_calls[0].sites=0;
 });
 const host=d.getElementById('reference'),ids=Array.from({length:26},(_,i)=>'Проверка'+String(i).padStart(2,'0'));
 const names=title=>rows(expand(detail(host,title),w)).map(n=>n.textContent.split(/[.:]/)[0]);
 assert.deepEqual(names('Feature envy candidates'),ids.slice(1));
 assert.deepEqual(names('Server calls'),ids.filter((_,i)=>i!==0&&i!==2));
 assert.deepEqual(names('Server call forwarding'),ids.slice(2));dom.window.close();
});
test('depth ranking: collapsed production vertices and a card for every member',()=>{
 const {dom,d,w}=open('full',r=>{
  const keys=r.head.modules.map(m=>m.key);r.head_metrics.cycles=[{modules:[keys[1],keys[0]],edges:[]}];
  r.head_metrics.modules.forEach(m=>{m.depth=0;m.depth_next=null;});
 });
 const block=expand(detail(d.getElementById('reference'),'Chain depth'),w);
 assert.deepEqual(rows(block).map(n=>n.textContent),['Document.Данные/Manager: depth 0, chain: cycle: Document.Данные/Manager, Document.Заказ/Manager']);
 assert.equal(card(d,'Document.Заказ/Manager').querySelector('.reference-depth').textContent,'Depth: 0, chain: cycle: Document.Данные/Manager, Document.Заказ/Manager.');dom.window.close();
});
test('tasks: exclude zeros and explain missing task numbers',()=>{
 const a=open('full',r=>{r.history.modules[0].tasks=0;});
 const block=expand(detail(a.d.getElementById('history'),'Tasks per module'),a.w);
 assert.deepEqual(rows(block).map(n=>n.textContent.split(':')[0]),['Document.Данные/Manager','Document.Тест/Manager']);a.dom.window.close();
 const b=open('full',r=>{r.history.modules.forEach(m=>m.tasks=0);});
 assert.equal(detail(b.d.getElementById('history'),'Tasks per module'),undefined);
 assert.ok(b.d.getElementById('history').textContent.includes('No task numbers in module changes in this window.'));b.dom.window.close();
});
test('object containers: both labels appear beside the hint',()=>{
 const {dom,d,w}=open('containers');
 const block=expand(detail(d,'Objects without components'),w);
 assert.ok(block.querySelector('.unplaced-object').textContent.startsWith('Document.Заказ · containers only: Общее, Второе. Add to subsystem'));dom.window.close();
});
test('finding sites: ten and eleven entries, remaining count and duplicate lines',()=>{
 for(const count of [10,11]) {
  const {dom,d,w}=open('full',r=>{r.findings=[{rule:'new-cycle',level:'warn',title:'Cycle',message:'Check the cycle.',sites:Array.from({length:count},(_,i)=>({file:'ERP/А.bsl',line:i===10?10:i+1}))}];});
  expand(detail(d,'Warnings'),w);const host=d.querySelector('.finding-sites');assert.deepEqual([...host.querySelectorAll('li')].map(n=>n.textContent),Array.from({length:10},(_,i)=>'ERP/А.bsl:'+(i+1)));
  const rest=detail(host,'Remaining sites');assert.equal(!!rest,count===11);
  if(rest){assert.ok(rest.firstElementChild.textContent.includes('Remaining sites · 1'));expand(rest,w);assert.deepEqual([...host.querySelectorAll('li')].map(n=>n.textContent),[...Array.from({length:10},(_,i)=>'ERP/А.bsl:'+(i+1)),'ERP/А.bsl:10']);}
  dom.window.close();
 }
});
test('label guard: used manager methods from LabelContext',()=>{
 const {dom,d,w}=open();const host=card(d,'Document.Заказ/Manager');
 assert.deepEqual([...w.__page.head_metrics.modules[0].callers[0].methods_used],[pages.labels.method]);
 assert.ok(host.textContent.includes('33.3%) · '+pages.labels.method+' · topics:'));
 for(const bad of ['ERP:Document.','ManagerModule'])assert.equal(host.textContent.includes(bad),false);dom.window.close();
});
test('history: word forms for 1, 2, 5 and 11 from the shared formatter',()=>{
 const {dom,d,w}=open('counts');const block=expand(detail(d.getElementById('history'),'Tasks per module'),w);
 assert.deepEqual(rows(block).map(n=>n.textContent),[
 'Проверка03: 11 changes, 11 tasks, wide commits 0.0%, hotspot, pain zone',
 'Проверка02: 5 changes, 5 tasks, wide commits 0.0%, hotspot, pain zone',
 'Проверка01: 2 changes, 2 tasks, wide commits 0.0%, hotspot, pain zone',
 'Проверка00: 1 change, 1 task, wide commits 0.0%, hotspot, pain zone']);dom.window.close();
});
console.log(`${passed} DOM scenarios passed`);
test('comparison chain: only cycle members without internal edges',()=>{
 const {dom,d,w}=open('scope_cycles');
 for(const side of [w.__page.head_metrics,w.__page.base_metrics])assert.deepEqual(Object.keys(side.cycles[0]),['modules']);
 const block=expand(detail(d.getElementById('reference'),'Chain depth'),w);
 assert.deepEqual(rows(block).map(n=>n.textContent),['Document.Заказ/Manager: depth 1, chain: Document.Заказ/Manager → cycle: Document.Данные/Manager, Document.Тест/Manager']);dom.window.close();
});
console.log(`${passed} DOM scenarios passed`);
// Cards and tooltips render lazily. Open every card and trigger each tooltip.
function checkCards(d,w,label) {
 const seen=new Set();let opened=0;
 for(;;) {
  const next=[...d.querySelectorAll('#app button.link')].find(b=>!seen.has(b.textContent));
  if(!next)break;seen.add(next.textContent);next.click();
  const box=d.querySelector('.card');if(!box||box.hidden)continue;opened++;
  for(const n of [...box.querySelectorAll('details')])expand(n,w);
  assert.doesNotMatch(box.textContent,/null|undefined/,label+': card '+next.textContent);
  for(const node of box.querySelectorAll('[title]'))assert.doesNotMatch(node.title,/null|undefined/,label+': '+node.title);
  const targets=[...box.querySelectorAll('.tip-target')];
  for(const node of targets) {
   node.dispatchEvent(new w.MouseEvent('click',{bubbles:true}));
   const tip=d.getElementById('tip');assert.equal(tip.hidden,false,label);
   assert.doesNotMatch(tip.textContent,/null|undefined/,label+': card tooltip '+next.textContent);
  }
  if(box.querySelector('.brick'))assert.ok(targets.length>0,label);
 }
 return opened;
}
function revealAll(d,w) {
 for(;;) {
  const hidden=[...d.querySelectorAll('#app details')].filter(n=>!n.open);
  const more=[...d.querySelectorAll('#app button')].filter(n=>!n.hidden&&n.textContent.startsWith('Show more'));
  if(!hidden.length&&!more.length)break;
  hidden.forEach(n=>expand(n,w));more.forEach(n=>n.click());
 }
}
test('empty history: reasons for all empty sections',()=>{
 const {dom,d}=open('empty_history');
 const reasons={reference:[
  'No feature envy candidates.','No production modules for depth calculation.',
  'No client methods with server calls.','No common modules have the "Server call" flag.',
  'No exported declarations.','No overloaded modules.'
 ],history:[
  'No strong subsystem pairs in this window.','No strong module pairs across components.',
  'No strong pairs involving objects without components.',
  'Co-changes within a component or family: no strong pairs across objects.'
 ]};
 for(const [id,values] of Object.entries(reasons))for(const reason of values)assert.ok(d.getElementById(id).textContent.includes(reason),reason);
 assert.equal(d.getElementById('reference').querySelectorAll('details').length,0);dom.window.close();
});
test('shotgun surgery: own production exports, callers, share, label and location',()=>{
 const {dom,d,w}=open('summary',r=>{
  r.head.modules=r.head.modules.slice(0,8);
  r.head.modules[0].role='test';r.head.modules[1].belonging='adopted';r.head.modules[2].methods[0].export=false;
  r.head.modules[3].methods.push({...r.head.modules[3].methods[0],name_line:20,line_start:20,line_end:26});
  const keys=r.head.modules.map(m=>m.key);
  r.head.edges=[[0,3],[1,3],[0,3],[3,3],[0,4],[0,5],[0,6]].map(([from,to])=>({kind:'call',from_module:keys[from],from_method:'Рассчитать',to:{internal:{module:keys[to],method:'РАССЧИТАТЬ'}},file:'ERP/Вызов.bsl',line:1}));
  r.history.modules=r.history.modules.filter(h=>h.module!==keys[7]);
  r.history.modules[3].wide_commit_share=0.1;r.history.modules[4].wide_commit_share=0.5;r.history.modules[5].wide_commit_share=0.75;r.history.modules[6].wide_commit_share=0.5;
 });
 const block=expand(detail(d.getElementById('reference'),'Shotgun surgery:'),w);
 assert.deepEqual(rows(block).map(n=>n.textContent),[
  'Проверка03.Рассчитать (line 3): caller modules 2, wide commits: 10.0%',
  'Проверка03.Рассчитать (line 20): caller modules 2, wide commits: 10.0%',
  'Проверка05.Рассчитать (line 3): caller modules 1, wide commits: 75.0%',
  'Проверка04.Рассчитать (line 3): caller modules 1, wide commits: 50.0%',
  'Проверка06.Рассчитать (line 3): caller modules 1, wide commits: 50.0%',
  'Проверка07.Рассчитать (line 3): caller modules 0, wide commits: history unavailable'
 ]);dom.window.close();
 const absent=open('full',r=>{r.head.modules.forEach(m=>m.belonging='adopted');});
 assert.ok(absent.d.getElementById('reference').textContent.includes('No exported declarations.'));absent.dom.window.close();
});
test('Shotgun surgery ranking renders lazily in full',()=>{
 const {dom,d,w}=open('paged',r=>{r.head.modules[0].methods.forEach(m=>m.export=true);});
 const block=detail(d.getElementById('reference'),'Shotgun surgery:');assert.equal(rows(block).length,0);expand(block,w);
 assert.equal(rows(block).length,100);const more=block.querySelector('button');more.click();assert.equal(rows(block).length,200);more.click();
 assert.equal(rows(block).length,207);assert.equal(more.hidden,true);dom.window.close();
});
test('missing value guard: all sample pages and optional groups',()=>{
 for(const mode of Object.keys(pages).filter(key=>typeof pages[key]==='string'&&pages[key].startsWith('<!doctype'))) {
  const {dom,d,w}=open(mode);revealAll(d,w);
  assert.doesNotMatch(d.getElementById('app').textContent,/null|undefined/,mode);
  for(const node of d.querySelectorAll('[title]'))assert.doesNotMatch(node.title,/null|undefined/,mode);
  const opened=checkCards(d,w,mode);if(d.querySelector('.project-table tbody button'))assert.ok(opened>0,mode);dom.window.close();
 }
 // Omit optional history, callers, regions, parameters, envy and server calls. Leave the interceptor target unset.
 for(const mode of ['full','summary','diff']) {
  const {dom,d,w}=open(mode,r=>{
   r.history=null;r.history_note='History disabled in settings.';
   for(const side of [r.head,r.base].filter(Boolean))for(const m of side.modules)for(const method of m.methods??[]) {method.regions=[];method.parameters=[];if(method.hook)method.hook.target=null;}
   for(const side of [r.head_metrics,r.base_metrics].filter(Boolean))for(const s of side.modules) {s.envy=[];s.callers=[];s.callees=[];s.externals=[];s.server_calls=[];s.caller_groups=[];s.unused_exports=[];}
  });
  revealAll(d,w);assert.ok(checkCards(d,w,mode+' without data')>0,mode);dom.window.close();
 }
 for(const onlyThrough of [false,true]) for(const missing of [1,2,3]) {
  const {dom,d,w}=open('summary',r=>{
   r.components.contract_violations.forEach(v=>{if(missing&1)v.from_group=null;if(missing&2)v.to_group=null;});
   if(onlyThrough)r.settings.effective.architecture.only_through=[{name:'Договор00',group:'Назначение',modules:[]}];
   r.components.unplaced[0].hint={kind:'existing',target:null,sites:0,basis:'Name'};
   r.components.components[0].group_users=[[{component:'missing label',sites:2}]];
  });revealAll(d,w);const text=d.getElementById('app').textContent;
  assert.doesNotMatch(text,/null|undefined/);assert.ok(text.includes('unspecified source group')||text.includes('unspecified target group'));
  assert.ok(text.includes('basis: unspecified'));assert.ok(text.includes('No subsystem specified: sites 2'));dom.window.close();
 }
});
console.log(`${passed} DOM scenarios passed`);
