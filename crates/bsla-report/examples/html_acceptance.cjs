// Check regenerated pages with BSLA_HTML_JSDOM=... node html_acceptance.cjs <directory>.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {JSDOM,VirtualConsole,requestInterceptor}=require(process.env.BSLA_HTML_JSDOM);
const directory=process.argv[2];
const referenceTotals={
  'ПадьЛуг_ЗаплатыСборкаРезультат':8,
  'ПадьЛуг_ЗаплатыОтбор':17,
  'ПадьЛуг_ЗаплатыПакеты':35,
  'ПадьЛуг_ЗаплатыВыбираемыеПоля':39,
  'ПадьЛуг_ЗаплатыКолонкиОбъединения':26,
  'ПадьЛуг_ЗаплатыСоединения':15,
  'ПадьЛуг_ЗаплатыУсловияСоединений':2,
  'ПадьЛуг_ЗаплатыМатериализация':0
};
async function main() {
for(const mode of ['diff','analyze','query']) {
  const file=path.join(directory,mode+'.html'),html=fs.readFileSync(file,'utf8'),errors=[],requests=[];
  const console=new VirtualConsole();console.on('jsdomError',e=>errors.push(e.message));
  console.on('error',message=>errors.push(message));
  const dom=new JSDOM(html,{runScripts:'dangerously',resources:{interceptors:[requestInterceptor(request=>{requests.push(request.url);return new Response("");})]},virtualConsole:console,
    beforeParse(w){
      w.HTMLElement.prototype.scrollIntoView=function(){};
      // jsdom lacks layout. Stub measurement only and calculate fit below.
      w.__matrixWidth=1290;
      w.HTMLElement.prototype.getBoundingClientRect=function(){return {width:this.classList.contains('matrix-pair') ? w.__matrixWidth : this.parentElement?.classList.contains('matrix-name-measure') ? this.textContent.length*7 : 0};};
    }});
  await new Promise(resolve=>{if(dom.window.document.readyState==="complete") resolve();else dom.window.addEventListener("load",resolve);});
  const d=dom.window.document,result={mode,bytes:Buffer.byteLength(html)};
  if(mode==='diff') {
    assert.ok(result.bytes<=1500000);
    assert.equal(d.querySelector('.cohesion-rows').firstElementChild.classList.contains('split-frame'),true);
    assert.equal(d.querySelector('.cohesion-rows').children.length,1);
    const [before,after]=d.querySelectorAll('.diff-matrices .matrix');
    result.rows=[before,after].map(t=>t.querySelectorAll('.file-row').length);
    assert.deepEqual(result.rows,[28,28]);
    result.hatched=before.querySelectorAll('tbody .topic-hatch').length;assert.equal(result.hatched,166);
    assert.equal(after.querySelectorAll('tbody .topic-hatch').length,0);
    const labels=[...after.querySelectorAll('thead tr:first-child .module')].map(n=>n.textContent);
    const totals=[...after.querySelectorAll('tfoot td')].slice(0,-1).map(n=>Number(n.textContent));
    result.columnTotals=Object.fromEntries(labels.map((label,i)=>[label,totals[i]]));
    assert.deepEqual(result.columnTotals,referenceTotals);
    result.sites=[before,after].map(t=>Number(t.querySelector('tfoot tr').lastChild.textContent));
    assert.deepEqual(result.sites,[142,142]);
    result.scores=[...d.querySelectorAll('.score .val')].map(n=>n.textContent);
    result.brickTopics=[...new Set([...d.querySelectorAll('.before-box .brick')].map(n=>n.textContent))];
    assert.deepEqual(result.brickTopics,['1','2','3','4','5','6','7','8']);
    assert.equal(d.querySelector('.revisions').textContent,'BEFORE c0de00ed → AFTER fd6456ce');
    assert.equal([...d.querySelectorAll('details')].find(n=>n.firstElementChild.textContent.startsWith('Other changed modules')).open,false);
    result.verdict=d.querySelector('.diff-verdict').textContent;
    assert.equal(d.querySelector('h1').nextElementSibling.className,'diff-verdict');
    const key=d.querySelector('header details.key');assert.equal(key.open,false);
    const topics=[...d.querySelectorAll('.before-box .swatch')].map(n=>n.textContent);
    assert.equal(topics[0],'1. СвойстваВыборки (3 methods)');
    result.calculatedLayouts=[];
    for(const viewport of [1440,1024]) {
      // .page: max-width 1400, padding 32 (16 at <=1100). .fig: padding 22 + border 1.
      const page=Math.min(1400,viewport),padding=viewport<=1100 ? 16 : 32,available=page-2*padding-2*23;
      dom.window.__matrixWidth=available;dom.window.dispatchEvent(new dom.window.Event('resize'));
      const pair=d.querySelector('.diff-matrices .matrix-pair');
      assert.equal(pair.classList.contains('side-by-side'),false);
      const widths=[before,after].map(table=>{
        const columns=table.querySelectorAll('th.module').length;
        assert.equal(columns,8);
        const cols=[...table.querySelectorAll('col')].map(c=>parseFloat(c.style.width));
        assert.ok(cols[0]>=180 && cols[0]<=330);
        assert.deepEqual(cols.slice(1,-1),Array(8).fill(66));assert.equal(cols.at(-1),60);
        const width=cols.reduce((a,b)=>a+b,0);
        assert.equal(width,Number(table.dataset.contentWidth));assert.equal(width,parseFloat(table.style.width));
        // Even the upper bound on label widths fits, including "Total".
        assert.ok(330+columns*66+60<=available);
        assert.ok(width<=available);
        for(const label of table.querySelectorAll('tbody .file')) {
          assert.equal(label.title,label.closest('tr').dataset.file);
          assert.equal(dom.window.getComputedStyle(label).overflowWrap,'anywhere');
        }
        for(const badge of table.querySelectorAll('.row-group th,.fan,.extra-topics')) assert.equal(dom.window.getComputedStyle(badge).whiteSpace,'nowrap');
        return width;
      });
      result.calculatedLayouts.push({viewport,page,available,widths,upperBound:330+8*66+60});
    }
  } else if(mode==='analyze') {
    result.initialRows=d.querySelectorAll('.project-table tbody tr').length;
    assert.equal(result.initialRows,100);
    const details=[...d.querySelectorAll('details')];
    for(const title of ['Cycles with edges and call sites','Modules over thresholds'])
      assert.equal(details.find(n=>n.firstElementChild.textContent.startsWith(title)).open,true);
  } else {
    for(let level=0;level<2;level++) {
      for(const node of [...d.querySelectorAll('.query-tree details')]) {
        node.open=true;node.dispatchEvent(new dom.window.Event('toggle'));
      }
    }
    assert.equal(d.querySelectorAll('.query-tree li>li').length,0);
    const buttons=[...d.querySelectorAll('.query-tree button')].filter(n=>n.textContent.startsWith('Show more'));
    for(const button of buttons) {
      const [shown,total]=button.textContent.match(/\d+/g).map(Number);
      assert.equal(button.hidden,shown===total);
    }
    result.treeNodes=d.querySelectorAll('.query-tree li').length;
    result.moreButtons=buttons.map(n=>({text:n.textContent,hidden:n.hidden}));
    assert.equal(d.querySelectorAll('.query-tree summary').length>0,true);
  }
  assert.deepEqual(errors,[]);assert.deepEqual(requests,[]);
  result.errors=errors.length;result.externalRequests=requests.length;
  process.stdout.write(JSON.stringify(result)+'\n');dom.window.close();
}

}
main().catch(error=>{process.stderr.write(error.stack+"\n");process.exitCode=1;});
