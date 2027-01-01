(() => {
  "use strict";
  const app = document.getElementById("app");
  const R = unpackPage(JSON.parse(document.getElementById("report").textContent));
  const folds = JSON.parse(document.getElementById("name-fold").textContent);
  const fold = text => Array.from(String(text), ch => folds[ch] ?? ch).join("");
  const cmp = (a, b) => a < b ? -1 : a > b ? 1 : 0;
  const target = edge => edge.to.internal ?? edge.to.external;
  const internal = edge => edge.to.internal;
  const kinds = {common_module:"Common module",manager_module:"Manager",object_module:"Object",record_set_module:"Record set",value_manager_module:"Value manager",form_module:"Form",command_module:"Command",application_module:"Application / session",unknown:"Unknown"};
  const states = {no_calls:"no calls",tests_only:"tests only",internal_only:"within the module only"};
  const sources = {settings:"settings",split:"split",regions:"interface areas",lcom4:"Cohesion components"};
  const levels = {info:"Information",warn:"Warnings",block:"Blocking"};
  const basis = {name_and_body:"by name and body",name:"by name",near_name:"by similar name",similarity:"by body similarity",callers:"by callers"};
  const modeNames = {project:"Entire project",diff:"BEFORE and AFTER",query:"Selection"};
  function appendText(node,value) {
    const pieces=String(value).split(/(?<=[/_])/u);
    pieces.forEach((text,i) => {if(i) node.append(document.createElement("wbr"));node.append(text);});
  }
  function el(tag, attrs = {}, ...children) {
    const node = document.createElement(tag);
    for (const [key, value] of Object.entries(attrs)) {
      if (value === null || value === undefined || value === false) continue;
      if (key === "class") node.className = value;
      else if (key === "text") appendText(node,value);
      else node.setAttribute(key, String(value));
    }
    for (const child of children.flat(Infinity)) {
      if (child !== null && child !== undefined && child !== false) {
        if (typeof child === "string") appendText(node,child); else node.append(child);
      }
    }
    return node;
  }
  const button = (text, action, cls = "action") => {
    const node = el("button", {type:"button",class:cls,text});
    node.addEventListener("click", action);
    return node;
  };
  const empty = () => el("div", {class:"empty-note",text:"No entries"});
  function section(title, lead, host = app) {
    const node = el("section", {class:"fig"}, el("h2", {text:title}), lead && el("p", {class:"lead",text:lead}));
    host.append(node);
    return node;
  }
  function paged(items, render, size = 100) {
    const host = el("div"), list = el("ul", {class:"list"});
    const more = button("Show more", append);
    let offset = 0;
    function append() {
      const fragment = document.createDocumentFragment();
      for (const item of items.slice(offset, offset + size)) {
        const content=render(item);
        fragment.append(content?.tagName === "LI" ? content : el("li", {},content));
      }
      offset = Math.min(items.length, offset + size);
      list.append(fragment);
      more.hidden = offset >= items.length;
      more.textContent = `Show more (${offset} of ${items.length})`;
    }
    if (!items.length) return empty();
    host.append(list, more);
    append();
    return host;
  }
  function details(title, count, render, expanded = ["Split modules","Moved methods","New edges","Removed edges","New cycles",levels.block,levels.warn].includes(title)) {
    if (!count) return document.createDocumentFragment();
    const node = el("details", {class:"details"}, el("summary", {text:`${title} · ${count}`}));
    function load() {
      if (node.open && !node.dataset.loaded) {
        node.dataset.loaded = "true";
        node.append(render());
      }
    }
    node.addEventListener("toggle",load);
    if (expanded) {node.open=true;load();}
    return node;
  }
  function index(snapshot, metrics) {
    if (!snapshot) return null;
    return {snapshot, metrics, callerFiles:snapshot.totals.caller_files, testCallerFiles:snapshot.totals.test_caller_files, modules:new Map([...(snapshot.endpoints ?? []),...snapshot.modules].map(m => [m.key,m])),
      stats:new Map((metrics?.modules ?? []).map(m => [m.module,m]))};
  }
  const H = index(R.head, R.head_metrics), B = index(R.base, R.base_metrics);
  // Topic numbers are local to each comparison block.
  function topicKey(module, topic, side) {
    if (topic.source === "split") {
      if (side === B) {
        const destinations=[...new Set((R.diff?.methods_moved ?? []).filter(m => m.from === module.key &&
          topic.methods.some(method => fold(method) === fold(m.method))).map(m => m.to))];
        if(destinations.length === 1) return JSON.stringify(["split",destinations[0]]);
      } else if (R.diff?.modules_split.some(s => s.into.includes(module.key)) && side.stats.get(module.key)?.topics.length === 1)
        return JSON.stringify(["split",module.key]);
      return JSON.stringify(["split",module.key,topic.name]);
    }
    if (side === H && topic.source === "settings") {
      const split=R.diff?.modules_split.find(s => s.into.includes(module.key));
      const donor=B?.stats.get(split?.from);
      if (donor?.topics.some(t => t.source === "split" && topicKey(B.modules.get(split.from),t,B) === JSON.stringify(["split",module.key])) &&
          side.stats.get(module.key)?.topics.length === 1) return JSON.stringify(["split",module.key]);
    }
    return JSON.stringify([topic.source,topic.source === "settings" ? null : module.key,topic.name]);
  }
  // Interface areas belong to individual declarations, even for identical names.
  function methodTopic(method,topics) {
    const standard=method.regions?.findIndex(r=>['программныйинтерфейс','public','служебныйпрограммныйинтерфейс','internal','служебныепроцедурыифункции','private'].includes(fold(r))) ?? -1;
    const region=method.export&&standard>=0&&['программныйинтерфейс','public','служебныйпрограммныйинтерфейс','internal'].includes(fold(method.regions[standard])) ? method.regions[standard+1] : null;
    return topics.find(t=>t.methods.some(m=>fold(m)===fold(method.name))&&(t.source!=='regions'||region!=null&&fold(t.name)===fold(region)));
  }
  function topicPalette(entries) {
    const keys=[];
    for (const {module,side} of entries) {
      const topics=side.stats.get(module.key)?.topics ?? [];
      for (const method of module.methods) {
        const topic=methodTopic(method,topics);
        if (topic) keys.push(topicKey(module,topic,side));
      }
    }
    return new Map([...new Set(keys)].map((key,i) => [key,i]));
  }
  const words={site:["site","sites"],file:["file","files"],method:["method","methods"],
    topic:["topic","topics"],module:["module","modules"],line:["line","lines"],
    export:["export","exports"],extra:["extra topic","extra topics"]};
  function count(n,kind) {
    return n+" "+words[kind][n===1 ? 0 : 1];
  }
  const lcomHelp="Cohesion counts connected components in the method graph (internal calls and shared variables). Topics come from settings or a split, falling back to Cohesion components. Counts can differ. Independent stateless functions are fine.";
  const name = (key, side = H) => side?.modules.get(key)?.label ?? H.modules.get(key)?.label ?? B?.modules.get(key)?.label ?? R.labels.modules[key] ?? key;
  const moduleButton = (key, side = H) => {
    const cardSide=[side,H,B].find(s=>s?.modules.get(key)?.methods);
    return cardSide ? button(name(key,side),()=>showCard(key,cardSide),'link') : el('span',{text:name(key,side)});
  };
  const features=createSections({R,H,B,el,section,paged,details,name,moduleButton,fold,count});
  function evaluated(module,stats,key,side) {
    let n=stats[key], cls='';
    const oldKey=R.diff?.metric_deltas.find(d=>d.head_module===module.key)?.base_module;
    const old=side===H&&oldKey ? B?.stats.get(oldKey)?.[key] : undefined;
    if(key==='ce') {const limit=threshold(module,'ce');cls=!limit?'':n>limit?'bad':n>Math.floor(limit/2)?'mid':'ok';}
    if(key==='lcom4'&&module.has_state&&n>0) {const t=R.settings.effective.thresholds;cls=!t.cohesion_red&&!t.cohesion_yellow?'':t.cohesion_red>0&&n>=t.cohesion_red?'bad':t.cohesion_yellow>0&&n>=t.cohesion_yellow?'mid':'ok';}
    if(key==='lines'&&exceeds(n,threshold(module,'module_lines'))) cls='bad';
    const assess=key!=='lines'||exceeds(n,threshold(module,'module_lines'))||exceeds(old,threshold(module,'module_lines'));
    let text=key==='lcom4'&&n===0 ? '—' : String(n);
    if(old!==undefined&&old!==null&&!(key==='lcom4'&&n===0)) text+=assess ? n===old?' =':`${n>old?' ↑ worse':' ↓ better'} (was ${old})` : n!==old?` (${n>old?'+':''}${n-old})`:'';
    return el('span',{class:cls?'tl '+cls:'',text});
  }
  function threshold(module, key) {

    const settings = R.settings.effective;
    return module.role === "test" ? (settings.thresholds_test[key] ?? settings.thresholds[key]) : settings.thresholds[key];
  }
  const exceeds = (n, limit) => limit > 0 && n > limit;
  function light(n, limit) {
    return el("span", {class:`tl ${!limit ? "" : n <= Math.floor(limit/2) ? "ok" : n > limit ? "bad" : "mid"}`,text:n,
      title:!limit ? "Threshold disabled" : `Outgoing coupling: good up to ${Math.floor(limit/2)}, borderline ${Math.floor(limit/2)+1}..${limit}, poor above ${limit}. Thresholds come from settings`});
  }
  function ceLegend() {
    const group = (label,limit) => el("div", {class:"keyrow"},el("b", {text:label}),limit ? [
      el("span", {},el("i", {class:"tl ok",text:`≤${Math.floor(limit/2)}`}),`good: up to ${Math.floor(limit/2)}`),
      el("span", {},el("i", {class:"tl mid",text:`${Math.floor(limit/2)+1}..${limit}`}),`borderline: ${Math.floor(limit/2)+1}..${limit}`),
      el("span", {},el("i", {class:"tl bad",text:`>${limit}`}),`poor: above ${limit}`)
    ] : el("span", {text:"Threshold disabled. Outgoing coupling is unrated"}));
    const normal = R.settings.effective.thresholds.ce, test = R.settings.effective.thresholds_test.ce ?? normal;
    return el("div", {class:"ce-legend"},group("Outgoing coupling · production",normal),test !== normal && group("Outgoing coupling · tests",test),
      el("div", {class:"muted",text:"Thresholds come from the active report settings."}));
  }
  function brickLegend() {
    return el("div", {class:"legend brick-legend"},[["","Exported"],[" svc","Internal"],[" dead","Exported with no calls"]].map(([cls,label]) =>
      el("span", {class:"li"},el("span", {class:`brick m1${cls}`,text:"1","aria-hidden":"true"}),label)),
      el("span", {text:"Color and number identify the method topic. Cohesion components share a muted color and a thin border. Cohesion is unrated. Independent stateless functions are fine."}));
  }
  function matrixLegend() {
    return el("div", {class:"legend matrix-legend"},[1,2,4,7].map((n,i) => el("span", {class:"li"},
      el("span", {class:`cell nb${i+1}`,text:n}),["1 site","2–3 sites","4–6 sites","7+ sites"][i])),
      el("span", {class:"li"},el("i", {class:"hsw"}),"Hatching marks files that depend on a module but use only some of its topics (settings / split)."),
      el("span", {class:"li"},el("span", {class:"extra-topics",text:"2"}),"Number of extra topics for the file."),
      el("span", {text:"Cell shading and Incoming coupling show counts without ratings. Incoming and Outgoing coupling totals sum module counts, so callers may count more than once. The yellow 3+ marker applies to the file."}));
  }
  const siteLevel = n => n === 0 ? 0 : n >= 7 ? 4 : n >= 4 ? 3 : n >= 2 ? 2 : 1;
  const fileLevel = (n, total) => n === 0 ? 0 : n === total ? 4 : n * 2 >= total ? 3 : n * 4 >= total ? 2 : 1;
  function metricsLine(module, stats, side) {
    if (!stats) return el("p", {class:"muted",text:"Module metrics unavailable"});
    const total = side.callerFiles;
    const mixed = ["settings","split","regions"].includes(stats.topic_source) && exceeds(stats.topic_count,threshold(module,"topics"));
    return el("div", {class:"metrics"},
      el("span", {}, "Outgoing coupling ", evaluated(module,stats,"ce",side)),
      el("span", {}, "Incoming coupling ", el("span", {class:`neutral nb${fileLevel(stats.ca_files,total)}`,text:`${count(stats.ca_files,"file")} · ${count(stats.ca_sites,"site")}`})),
      el("span", {text:`tests: ${count(stats.ca_test_files,"file")} · ${count(stats.ca_test_sites,"site")}`}),
      el("span", {text:`Instability ${formatInstability(stats.instability)}`}),
      el("span", {title:lcomHelp},"Cohesion ",evaluated(module,stats,"lcom4",side)),
      el("span", {class:mixed ? "hatch" : "",text:`${count(stats.topic_count,"topic")} · ${sources[stats.topic_source]}`}));
  }
  const tips = new WeakMap(), tip = document.getElementById("tip");
  let pinned = null;
  function withTip(node, describe, topic = null) {
    tips.set(node,describe);
    node.classList.add("tip-target");
    if (topic !== null) node.dataset.topic = topic;
    return node;
  }
  function highlight(topic) {
    document.querySelectorAll("[data-topic]").forEach(n => n.classList.toggle("dim",topic !== null && n.dataset.topic !== topic));
  }
  function hideTip() { tip.hidden = true; highlight(null); }
  function showTip(node, x, y, pin = false) {
    if (pinned && !pin) return;
    tip.replaceChildren();
    if (pin) tip.append(button("Close · Esc", () => {pinned=null;hideTip();}));
    tip.append(el("div", {text:tips.get(node)()}));
    tip.hidden = false;
    tip.classList.toggle("pinned",pin);
    positionTip(node,x,y,pin);
    highlight(node.dataset.topic ?? null);
  }
  function positionTip(node,x,y,pin) {
    const rect = tip.getBoundingClientRect(), anchor = node.getBoundingClientRect();
    let left=x+14, top=y+16;
    if (pin) {
      left=anchor.right+10;top=anchor.top;
      if (left+rect.width > innerWidth-12) left=anchor.left-rect.width-10;
      if (left < 12) {left=anchor.left;top=anchor.bottom+10;}
      if (top+rect.height > innerHeight-12) top=anchor.top-rect.height-10;
    }
    tip.style.left = `${Math.max(12,Math.min(left,innerWidth-rect.width-12))}px`;
    tip.style.top = `${Math.max(12,Math.min(top,innerHeight-rect.height-12))}px`;
  }
  for (const event of ["scroll","resize"]) window.addEventListener(event,() => {if (pinned) positionTip(pinned,0,0,true);},true);
  document.addEventListener("pointerover", event => {
    if (pinned) return;
    const node = event.target.closest(".tip-target");
    if (node && tips.has(node)) showTip(node,event.clientX,event.clientY);
    else hideTip();
    document.querySelectorAll(".matrix tr.hot").forEach(n => n.classList.remove("hot"));
    node?.closest("tr")?.classList.add("hot");
  });
  document.addEventListener("focusin", event => {
    const node = event.target.closest(".tip-target");
    if (!node || !tips.has(node)) return;
    const rect = node.getBoundingClientRect();
    showTip(node,rect.left,rect.bottom);
  });
  document.addEventListener("focusout", () => {if (!pinned) hideTip();});
  document.documentElement.addEventListener("mouseleave", () => {if (!pinned) hideTip();});
  document.addEventListener("keydown", event => {if (event.key === "Escape") {pinned=null;hideTip();}});
  document.addEventListener("click", event => {
    const node = event.target.closest(".tip-target");
    if (!node || !tips.has(node)) return;
    pinned = node;
    const rect = node.getBoundingClientRect();
    showTip(node,rect.left,rect.bottom,true);
  });
  function moduleBox(module, side, palette = topicPalette([{module,side}])) {
    const stats = side.stats.get(module.key);
    const box = el("article", {class:"mbox","data-module":module.key}, el("h3", {},moduleButton(module.key,side)),
      el("div", {class:"muted",text:module.path}));
    const bricks = el("div", {class:"bricks"}), legend = el("div", {class:"topic-list"});
    const topics = stats?.topics ?? [];
    const neutralPalette=topicPalette([{module,side}]);
    let lastGroup=null, groupHost=bricks;
    let methodOffset=0;
    const moreBricks=button("Show more methods",appendBricks);
    function appendBricks() {
    module.methods.slice(methodOffset,methodOffset+100).forEach(method => {
      const topic = methodTopic(method,topics);
      const key = topic ? topicKey(module,topic,side) : null;
      const neutral=!topic || topic.source === "lcom4";
      const n = (neutral ? neutralPalette : palette).get(key);
      const unused = stats?.unused_exports.find(u => fold(u.method) === fold(method.name));
      const group=neutral ? stats?.lcom4_groups?.findIndex(g => g.some(m => fold(m) === fold(method.name))) : -1;
      if (group >= 0 && group !== lastGroup) {
        groupHost=el("span", {class:"lcom-group",title:"Cohesion component "+(group+1)},el("small", {text:group+1}));
        bricks.append(groupHost);
      } else if (!(group >= 0)) groupHost=bricks;
      lastGroup=group;
      const brick = el("button", {type:"button",class:"brick m"+(neutral ? 0 : n%8+1)+(!method.export ? " svc" : "")+(unused ? " dead" : ""),
        "aria-label":method.name+", "+(method.export ? "exported" : "internal"),text:n === undefined ? "·" : n+1});
      brick.title=features.methodTip(method,module,side);
      brick.dataset.line=method.name_line ?? method.line_start;
      if(side===H&&R.diff?.body_lines?.[module.key]?.includes(method.name_line)) brick.classList.add("body-changed");
      groupHost.append(withTip(brick,() => features.methodTip(method,module,side)+"\n"+method.name+"\n"+(method.export ? "Exported" : "Internal")+" · lines "+method.line_start+"–"+method.line_end+"\nTopic: "+(topic ? fullTopicLabel(topic) : "unavailable")+(unused ? "\n"+states[unused.state] : ""),key));
    });
    methodOffset=Math.min(module.methods.length,methodOffset+100);
    moreBricks.hidden=methodOffset===module.methods.length;
    }
    const split=R.diff?.modules_split.find(s => s.from === module.key || s.into.includes(module.key));
    const names=split ? [name(split.from,B),...split.into.map(k => name(k,H))].map(s => Array.from(s)) : [];
    let prefixLength=0;
    while(names.length && prefixLength<names[0].length && names.every(s => fold(s[prefixLength] ?? "") === fold(names[0][prefixLength]))) prefixLength++;
    const prefix=names.length ? names[0].slice(0,prefixLength).join("") : "";
    const fullTopicLabel=t=>t.label ?? t.name;
    const topicLabel = t => {
      const label=fullTopicLabel(t);
      return prefix && fold(label).startsWith(fold(prefix)) ? label.slice(prefix.length) || label : label;
    };
    const topicNumber=t => (t.source === "lcom4" ? neutralPalette : palette).get(topicKey(module,t,side));
    [...topics].sort((a,b) => topicNumber(a)-topicNumber(b)).forEach(t => {
      const key=topicKey(module,t,side), n=topicNumber(t);
      if(n === undefined) return;
      legend.append(withTip(el("span", {class:"swatch m"+(t.source === "lcom4" ? 0 : n%8+1),title:fullTopicLabel(t)},el("i"),
        (n+1)+". "+topicLabel(t)+" ("+count(t.methods.length,"method")+")"),() => fullTopicLabel(t),key));
    });
    appendBricks();
    box.append(bricks,moreBricks,legend,el("div", {class:"muted",text:stats ? count(stats.lines,"line")+" · "+count(stats.methods,"method")+" · "+count(stats.exports,"export") : "Metrics unavailable"}),metricsLine(module,stats,side));
    return box;
  }
  function methodsTable(module, side) {
    if(!module.methods.length) return el("p",{class:"empty-note",text:"This module declares no methods."});
    const body=el('tbody');let offset=0;
    const more=button('Show more methods',append);
    function append() {
      for(const method of module.methods.slice(offset,offset+100)) {
      const calls = side.snapshot.edges.filter(e => internal(e)?.module === module.key && fold(target(e).method) === fold(method.name));
      body.append(el("tr", {},el("td", {text:method.label ?? method.name,title:features.methodTip(method,module,side)}),el("td", {text:method.export ? "export" : "internal"}),
        el("td", {text:`${method.line_start}–${method.line_end}`}),el("td", {},details("Sites",calls.length,() => sitesList(calls,side)))));
      }
      offset=Math.min(module.methods.length,offset+100);more.hidden=offset===module.methods.length;
    }
    append();
    return el("div", {class:"scroll method-table"},el("table", {},el("thead", {},el("tr", {},["Method","Kind","Lines","References including test and internal calls"].map(text => el("th", {text})))),body),more);
  }
  const edgeKinds = {call:"call",by_name:"reference by name",metadata:"metadata"};
  const edgeSources = {lsp:"BSL LS",own:"built-in parser",both:"both sources"};
  const siteText = (edge, side) => {
    const to = target(edge);
    const destination = internal(edge) ? name(to.module,side) : `external target: ${R.labels.external[to.module]}`;
    return `${edge.file}:${edge.line} ${edge.from_method ?? R.labels.objects?.[edge.file+"#"+edge.from_object] ?? "module body"} → ${destination}.${to.method} [${edgeKinds[edge.kind]}; ${edgeSources[edge.source]}]`;
  };
  function sitesList(edges, side = H) {
    return paged(edges,e => el("span", {text:siteText(e,side)}));
  }
  function matrixEdges(side, test, selected) {
    return side.snapshot.edges.filter(e => {
      const to = internal(e), from = side.modules.get(e.from_module);
      return e.kind === "call" && to && from && e.from_module !== to.module &&
        (test ? from.role === "test" : from.role === "production" && side.modules.get(to.module)?.role === "production") &&
        (!selected || selected.has(e.from_module) || selected.has(to.module));
    });
  }
  function splitParts(split) {
    const methods=B.modules.get(split.from)?.methods ?? [];
    const first=key => methods.findIndex(method => R.diff.methods_moved.some(m => m.from === split.from &&
      m.to === key && fold(m.method) === fold(method.name)));
    return [...new Set([...(H.modules.has(split.from) ? [split.from] : []),...split.into])].sort((a,b) =>
      (first(a)<0 ? Infinity : first(a))-(first(b)<0 ? Infinity : first(b)) || cmp(a,b));
  }
  function matrixData(side,test,selected,split=null) {
    let edges=matrixEdges(side,test,selected);
    const columns=new Map(), cells=new Map();
    let edgeColumn=e => internal(e).module;
    if (split) {
      const parts=splitParts(split), donor=B.modules.get(split.from);
      const topics=B.stats.get(split.from)?.topics ?? [];
      const topicPart=t => parts.find(k => topicKey(donor,t,B) === JSON.stringify(["split",k])) ??
        parts.find(k => k === t.name || name(k,H) === t.name);
      parts.forEach(k => columns.set(k,{label:name(k,H),module:side === B ? split.from : k}));
      if(side === B) {
        edges=edges.filter(e => internal(e).module === split.from);
        edgeColumn=e => topicPart(topics.find(t => t.methods.some(m => fold(m) === fold(target(e).method))) ?? {methods:[]});
        // Keep sites without an assigned part, including calls to the remaining donor module.
        if(edges.some(e => !edgeColumn(e))) {
          const unknown=split.from+"#unassigned", previous=edgeColumn;
          columns.set(unknown,{label:"No topic assigned",module:split.from});
          edgeColumn=e => previous(e) ?? unknown;
        }
      } else edges=edges.filter(e => parts.includes(internal(e).module));
    } else if(R.mode === "diff") edges=edges.filter(e => selected.has(internal(e).module));
    if(!split) {
      [...new Set([...edges.map(e => internal(e).module),...[...(selected ?? [])].filter(k => side.modules.has(k))])].sort(cmp)
        .forEach(k => columns.set(k,{label:name(k,side),module:k}));
    }
    for(const e of edges) {
      if(!cells.has(e.file)) cells.set(e.file,new Map());
      const row=cells.get(e.file), key=edgeColumn(e);
      if(!row.has(key)) row.set(key,[]);
      row.get(key).push(e);
    }
    function extra(file,key) {
      const row=cells.get(file);
      if(split && side === B) return row?.size && !row.has(key) ? 1 : 0;
      const list=row?.get(key) ?? [], stats=side.stats.get(key), module=side.modules.get(key);
      if(!list.length || !stats || !["settings","split","regions"].includes(stats.topic_source)) return 0;
      const callers=new Set(list.map(e => e.from_module)), used=new Set(stats.callers.filter(c => callers.has(c.module) && c.test === test).flatMap(c => c.topics_used));
      const exports=new Set(module.methods.filter(m => m.export).map(m => fold(m.name)));
      return stats.topics.filter(t => (stats.topic_source !== "regions" || t.source === "regions") && t.methods.some(m => exports.has(fold(m))) && !used.has(t.name)).length;
    }
    return {side,test,split,edges,columns,cells,extra};
  }
  function matrix(data,title,allCols,rows,state,redraw) {
    const {side,test,split,edges,cells,columns,extra}=data;
    const cols=allCols.slice(state.page*24,state.page*24+24), host=el("div", {class:"matrix-panel"});
    const label=key => columns.get(key)?.label ?? name(key,side === B ? H : B);
    const colTotal=key => [...cells.values()].reduce((n,row) => n+(row.get(key)?.length ?? 0),0);
    const callTitle=R.mode === "project" ? (test ? "Test calls to selected module" : "Production calls to selected module") : test ? "Test calls" : "Production calls";
    const table=el("table", {class:"matrix","data-side":side === B ? "base" : "head","data-split":split?.from},
      el("caption", {text:(title ? title+" · " : "")+callTitle+(split ? side === B ? " · files × donor module topics" : " · files × parts" : "")+" · "+count(edges.length,"site")}));
    const head=el("thead", {},el("tr", {},el("th", {class:"file",text:"File → "+(split && side === B ? "topic" : "module")}),cols.map(key =>
      el("th", {class:"module","data-column":key,title:label(key)},el("div", {class:"rot"},el("span", {},
        button(label(key),() => showCard(columns.get(key)?.module ?? key,side),"link"))))),el("th", {text:"Total"})));
    for(const [metric,field] of [["Outgoing coupling","ce"],[test ? "Incoming coupling (test files)" : "Incoming coupling (files)",test ? "ca_test_files" : "ca_files"],[test ? "Incoming coupling (test sites)" : "Incoming coupling (sites)",test ? "ca_test_sites" : "ca_sites"]]) {
      const keys=[...new Set(allCols.map(k => columns.get(k)?.module).filter(Boolean))];
      head.append(el("tr", {},el("th", {text:metric}),cols.map(key => {
        const moduleKey=columns.get(key)?.module, stats=side.stats.get(moduleKey), m=side.modules.get(moduleKey);
        return el("td", {},!stats ? "—" : field === "ce" ? light(stats.ce,threshold(m,"ce")) :
          el("span", {class:"neutral nb"+(field.endsWith("files") ? fileLevel(stats[field],test ? side.testCallerFiles : side.callerFiles) : siteLevel(stats[field])),text:stats[field]}));
      }),el("td", {class:"metric-total",title:"Sum across distinct modules. Each donor module counts once across topics",text:keys.reduce((n,k) => n+(side.stats.get(k)?.[field] ?? 0),0)})));
    }
    head.append(el("tr", {class:"file-heading"},el("th", {colspan:cols.length+2,text:"Call sites by file"})));
    const body=el("tbody");
    let lastSize=null;
    for(const file of rows.slice(0,state.visibleRows)) {
      const row=cells.get(file) ?? new Map(), used=row.size;
      if(used !== lastSize) {
        body.append(el("tr", {class:"row-group"},el("th", {colspan:cols.length+2,text:"Uses: "+count(used,split && side === B ? "topic" : "module")})));
        lastSize=used;
      }
      const module=side.snapshot.modules.find(m => m.path === file) ?? [...side.modules.values()].find(m => m.path === file);
      const fileLabel=el("th", {class:"file",scope:"row",title:file,text:module?.label ?? module?.name ?? file});
      const extras=allCols.reduce((n,k) => n+extra(file,k),0);
      if(extras) fileLabel.append(" ",el("span", {class:"extra-topics",text:count(extras,"extra")}));
      if(used>=3) fileLabel.append(" ",el("span", {class:"fan",text:count(used,"module")}));
      body.append(el("tr", {class:"file-row","data-file":file},fileLabel,cols.map(key => {
        const list=row.get(key) ?? [], hatch=extra(file,key);
        const td=el("td", {class:(hatch ? "topic-hatch" : "")+(!list.length ? " empty" : ""),"data-column":key});
        if(!list.length) {td.append("·");return td;}
        return el("td", {"data-column":key,class:hatch ? "topic-hatch" : ""},withTip(el("button", {type:"button",class:"cell nb"+siteLevel(list.length),text:list.length,
          "aria-label":file+" → "+label(key)+": "+count(list.length,"site")}),() => list.map(e => e.file+":"+e.line+" "+target(e).method).join("\n")));
      }),el("td", {class:"row-total",text:[...row.values()].reduce((n,list) => n+list.length,0)})));
    }
    table.append(head,body,el("tfoot", {},el("tr", {},el("th", {text:"Total sites"}),cols.map(key => el("td", {"data-column":key,text:colTotal(key)})),el("td", {text:edges.length}))));
    const more=button("Show more files ("+Math.min(state.visibleRows,rows.length)+" of "+rows.length+")",() => {state.visibleRows+=60;redraw();});
    more.hidden=state.visibleRows>=rows.length;
    if(allCols.length>24) {
      const prev=button("Previous modules",() => {state.page--;redraw();}), next=button("Next modules",() => {state.page++;redraw();});
      prev.disabled=state.page===0;next.disabled=(state.page+1)*24>=allCols.length;
      host.append(el("div", {class:"toolbar"},prev,el("span", {role:"status",text:"Modules "+(state.page*24+1)+"–"+Math.min((state.page+1)*24,allCols.length)+" of "+allCols.length+". Totals include all columns."}),next));
    }
    host.append(el("div", {class:"scroll"},table),more,matrixLegend());
    return host;
  }
  function sizeMatrix(table) {
    const measure=el("div", {class:"matrix-name-measure"});
    for(const label of table.querySelectorAll("th.file")) measure.append(el("span", {text:label.textContent}));
    document.body.append(measure);
    const fileWidth=Math.min(330,Math.max(180,...[...measure.children].map(n => Math.ceil(n.getBoundingClientRect().width)+16)));
    measure.remove();
    const columns=table.querySelectorAll("th.module").length, cellWidth=66, totalWidth=60;
    const width=fileWidth+columns*cellWidth+totalWidth;
    const group=el("colgroup", {},el("col", {style:"width:"+fileWidth+"px"}),
      Array.from({length:columns},() => el("col", {style:"width:"+cellWidth+"px"})),el("col", {style:"width:"+totalWidth+"px"}));
    table.querySelector("caption").after(group);
    table.style.width=width+"px";
    table.dataset.contentWidth=width;
  }
  let matrixId = 0;
  function matrices(host, sides, selected, split=null) {
    const id="matrix-tests-"+(++matrixId), state={page:0,visibleRows:60};
    const testInput=el("input", {type:"checkbox",id,name:id,"aria-label":"Separate test calls"});
    const view=el("div", {class:"matrix-pair"});
    function fit() {
      const widths=[...view.querySelectorAll(".matrix")].map(t => Number(t.dataset.contentWidth));
      view.style.setProperty("--base-width",(widths[0] ?? 0)+"px");
      view.style.setProperty("--head-width",(widths[1] ?? 0)+"px");
      view.classList.toggle("side-by-side",widths.length === 2 && widths[0]+widths[1]+12 <= view.getBoundingClientRect().width);
    }
    let data=[];
    function draw() {
      const allCols=[...new Set(data.flatMap(d => [...d.columns.keys()]))];
      if(!split) allCols.sort(cmp);
      const files=[...new Set(data.flatMap(d => [...d.cells.keys()]))];
      const uses=file => Math.max(...data.map(d => d.cells.get(file)?.size ?? 0));
      files.sort((a,b) => uses(b)-uses(a) || cmp(a,b));
      view.replaceChildren(...data.map((d,i) => {
        const rows=split ? files : files.filter(file => d.cells.has(file));
        if(!split) rows.sort((a,b) => d.cells.get(b).size-d.cells.get(a).size || cmp(a,b));
        return matrix(d,sides[i].title,allCols,rows,state,draw);
      }));
      view.querySelectorAll(".matrix").forEach(sizeMatrix);
      fit();
    }
    function reset() {state.page=0;state.visibleRows=60;data=sides.map(s => matrixData(s.side,testInput.checked,selected,split));draw();}
    testInput.addEventListener("change",reset);
    host.append(el("div", {class:"toolbar"},el("label", {},testInput,"Separate test calls")),view);
    reset();
    if(typeof ResizeObserver !== "undefined") new ResizeObserver(fit).observe(view);
    else window.addEventListener("resize",fit);
  }
  function cyclesList(cycles, side) {
    return paged(cycles,cycle => {
      const pairs = new Set(cycle.edges.map(e => JSON.stringify([e.from,e.to])));
      const edges = side.snapshot.edges.filter(e => e.kind === "call" && internal(e) && pairs.has(JSON.stringify([e.from_module,internal(e).module])));
      const label=cycle.modules.slice(0,10).map(k => name(k,side)).join(" ↔ ") + (cycle.modules.length > 10 ? ` · ${cycle.modules.length-10} more` : "");
      const title=`${label} · edges: ${cycle.edges.length}, sites: ${edges.length}`;
      const node=details(title,cycle.modules.length,() =>
        el("div", {},paged(cycle.modules,k => moduleButton(k,side)),paged(cycle.edges,e => `${name(e.from,side)} → ${name(e.to,side)}: ${count(e.sites,"site")}`),sitesList(edges,side)));
      if (cycle.modules.length) node.firstElementChild.textContent=title;
      return node;
    });
  }
  const over = (m,s) => s && (exceeds(s.ce,threshold(m,"ce")) || exceeds(s.lines,threshold(m,"module_lines")) ||
    (["settings","split","regions"].includes(s.topic_source) && exceeds(s.topic_count,threshold(m,"topics"))));
  const cycleModules = new Set(R.head_metrics.cycles.flatMap(c => c.modules));
  function graphLists(host, side = H) {
    const metrics = side.metrics;
    host.append(details("Cycles with edges and call sites",metrics.cycles.length,() => cyclesList(metrics.cycles,side),true));
    const tooHigh = side.snapshot.modules.filter(m => over(m,side.stats.get(m.key)));
    host.append(details("Modules over thresholds",tooHigh.length,() => paged(tooHigh,m => {
      const s = side.stats.get(m.key);
      return el("div", {},moduleButton(m.key,side),` · lines ${s.lines} / ${threshold(m,"module_lines")}, Outgoing coupling ${s.ce} / ${threshold(m,"ce")}, topics ${s.topic_count} / ${threshold(m,"topics")}`);
    }),true));

  }
  let cardHost, projectHost, secondaryHost;
  function showCard(key, side = H) {
    const module = side.modules.get(key);
    if (!module?.methods) return;
    const stats = side.stats.get(key);
    cardHost.replaceChildren();
    cardHost.hidden = false;
    cardHost.append(el("div", {class:"card-title"},el("h2", {text:`Details · ${name(key,side)}`}),el("div", {},R.mode === "project" && button("Back to list",() => {projectHost.scrollIntoView({block:"start"});}),button("Close",() => {cardHost.hidden=true;}))),moduleBox(module,side));
    if (stats) {
      cardHost.append(el("h3", {text:"Callers · extra dependency"}),
        el("p", {class:"lead",text:"The file depends on the whole module but uses only some of its exports. The fraction shows usage. Incoming coupling carries no rating."}),
        paged(stats.callers,c => el("div", {},moduleButton(c.module,side),` · ${c.test ? "tests" : "production"} · ${count(c.sites,"site")} · exports used: ${c.methods_used.length} / ${c.exports_total} (${formatRatio(c.methods_used.length,c.exports_total)}) · ${c.methods_used.join(", ")} · topics: ${c.topics_used.map(topic=>stats.topics.filter(t=>t.name===topic).map(t=>t.label ?? t.name).join(', ') || topic).join(", ")}`)),
        el("h3", {text:"Callees"}),paged(stats.callees,c => el("span", {},moduleButton(c.module,side),` · ${count(c.sites,"site")}`)),
        el("h3", {text:"External dependencies"}),paged(stats.externals,e => `${R.labels.external[e.module]} · ${count(e.sites,"site")}`),
        el("h3", {text:"Exports with no calls"}),paged(stats.unused_exports,u => `${u.method} · ${states[u.state]}`));
    }
    features.moduleInfo(cardHost,module,stats,side);
    cardHost.append(el("h3", {text:"Methods and references"}),methodsTable(module,side),el("h3", {text:"Selected module matrix · callers and callees"}));
    matrices(cardHost,[{side,title:R.mode === "project" ? "" : side === B ? "BEFORE" : "AFTER"}],new Set([key]));
    const edges = side.snapshot.edges.filter(e => e.from_module === key || internal(e)?.module === key);
    cardHost.append(details("All sites including internal calls, references by name and metadata",edges.length,() => sitesList(edges,side)));
    cardHost.scrollIntoView({block:"start",behavior:"auto"});
  }
  function splitSummary(split) {
    const selected=new Set([split.from,...splitParts(split)]);
    const before=matrixData(B,false,selected,split), after=matrixData(H,false,selected,split);
    const extras=data => [...data.cells.keys()].reduce((n,file) => n+[...data.columns.keys()].reduce((n,k) => n+data.extra(file,k),0),0);
    const callers=data => Math.max(0,...[...data.columns.keys()].map(key => [...data.cells.values()].filter(row => row.has(key)).length));
    const stats=B.stats.get(split.from), afterStats=splitParts(split).map(k => H.stats.get(k)).filter(Boolean);
    return {before,after,stats,was:[stats?.topic_count ?? 0,extras(before),before.cells.size,before.edges.length],
      now:[Math.max(0,...afterStats.map(s => s.topic_count)),extras(after),callers(after),after.edges.length]};
  }
  function header() {
    app.replaceChildren();
    const revision=side => (side.snapshot.revision.sha?.slice(0,8) ?? side.snapshot.revision.label)+
      (side.snapshot.revision.dirty ? " · uncommitted changes" : "");
    const heading=el("header", {},el("div", {class:"eyebrow",text:"bsl-architect · "+modeNames[R.mode]+" · schema "+R.schema_version}),
      el("h1", {text:"Architecture map"}));
    const service=el("div", {class:"run-info muted"},
      el("p", {class:"revisions",text:(B ? "BEFORE "+revision(B)+" → AFTER " : "REVISION ")+revision(H)}),
      el("p", {text:"Analyzer "+R.tool.analyzer_version+" · BSL LS "+R.tool.bsl_ls_version+" · Java "+R.tool.java_version+" · "+R.summary.exit_reason+" · code "+R.summary.exit_code+" · mode "+(R.run_mode === "warn" ? "warn" : "block")}));
    app.append(heading);
    if (R.mode === "query") {heading.append(service);return;}
    const key=el("details", {class:"key","aria-label":"Color key"},el("summary", {text:"Color key"}));
    key.append(ceLegend(),el("p", {text:"Outgoing coupling counts dependencies. The more modules you depend on, the more likely their changes are to break your code."}),
      el("p", {},el("span", {class:"ramp"},[1,2,3,4].map(n => el("i", {class:"nb"+n})))," Incoming coupling: gray-blue indicates volume. Many callers can be perfectly normal."),
      el("p", {class:"instability-key",text:"Instability = Outgoing coupling / (Incoming coupling by file + Outgoing coupling). Values near 0 indicate mostly incoming dependencies, near 1 mostly outgoing. A dash (—) means the denominator is zero."}),brickLegend());
    const values=side => {const t=side.snapshot.totals;return [t.modules,t.methods,t.edges,t.cycles];};
    let labels=["Modules","Methods","Edges","Cycles"], now=values(H), was=B ? values(B) : [];
    if(B && R.diff?.modules_split.length) {
      const summaries=R.diff.modules_split.map(split => ({split,...splitSummary(split)}));
      for(const {split,stats,before,after,now} of summaries) {
        const each=splitParts(split).every(k => H.stats.get(k)?.topic_count === 1);
        const countAfter=each ? ", one topic each" : ", maximum topics: "+now[0];
        heading.append(el("p", {class:"diff-verdict",text:"Module "+name(split.from,B)+": "+count(stats?.lines ?? 0,"line")+", "+count(stats?.topic_count ?? 0,"topic")+
          ", called by "+count(before.cells.size,"file")+" ("+count(before.edges.length,"site")+") → "+count(splitParts(split).length,"module")+countAfter+
          (each ? "" : ". Topic source AFTER: "+[...new Set(splitParts(split).map(k => sources[H.stats.get(k)?.topic_source]))].join(", "))}));
      }
      labels=["Most topics in one module","File dependencies on unused topics","Most files calling one module","Call sites"];
      // Summarize each split separately because their scopes can overlap.
      for(const {split,was,now} of summaries) appendScore(labels,was,now,name(split.from,B));
    } else if(R.mode === "diff" && B) {
      const diff=R.diff;
      labels=["Modules added","Modules removed","Modules renamed","Modules changed"];
      now=diff ? [diff.modules_added.length,diff.modules_removed.length,diff.modules_renamed.length,diff.modules_changed.length] : [0,0,0,0];
      heading.append(el("p", {class:"diff-verdict",text:"Added: "+count(now[0],"module")+", removed: "+count(now[1],"module")+", renamed: "+count(now[2],"module")+", changed: "+count(now[3],"module")+"."}));
      appendScore(labels,[],now);
    } else appendScore(labels,was,now);
    heading.append(service,key);
    function appendScore(labels,was,now,title="Report summary") {
      const score=el("section", {class:"score","aria-label":title});
      labels.forEach((label,i) => score.append(el("div", {class:"it"},el("div", {class:"lab",text:label}),
        el("div", {class:"val"},was.length>0 && el("span", {class:"was",text:was[i]}),was.length>0 && el("span", {class:"arr",text:"→"}),el("strong", {class:"now",text:now[i]})))));
      heading.append(score);
    }
  }
  function diffPage() {
    const diff = R.diff;
    if (!diff || !B) {section("Comparison unavailable","Missing base snapshot or comparison result.");return;}
    const changed = new Set([...diff.modules_added,...diff.modules_removed,...diff.modules_changed,
      ...diff.modules_renamed.flatMap(r => [r.from,r.to]),...diff.modules_split.flatMap(s => [s.from,...s.into])]);
    const cohesion = section("Cohesion","Each block represents a method in declaration order. Color and number identify the topic. For splits, BEFORE topics match AFTER modules. The view includes changed, added, removed, renamed and split modules.");
    const compare = el("div", {class:"compare cohesion-rows"});
    const seenBase=new Set(), seenHead=new Set();
    function pair(before,after,split=false,host=compare) {
      before.forEach(k => seenBase.add(k));after.forEach(k => seenHead.add(k));
      const entries=[...before.map(k => ({module:B.modules.get(k),side:B})),...after.map(k => ({module:H.modules.get(k),side:H}))].filter(e => e.module);
      const palette=topicPalette(entries);
      const column=(keys,side,label) => el("div", {},el("span", {class:"pill "+(side === H ? "after" : ""),text:label}),
        el("div", {class:side === H ? "after-grid" : "before-box"},keys.map(k => side.modules.has(k) && moduleBox(side.modules.get(k),side,palette))));
      host.append(el("div", {class:"coh"+(split ? " split-frame" : "")},column(before,B,"BEFORE"),el("div", {class:"arrow","aria-label":"BEFORE → AFTER transition",text:"→"}),
        el("div", {},split && el("div", {class:"side-title",text:"One module → "+after.length}),column(after,H,"AFTER"))));
    }
    for (const split of diff.modules_split) pair([split.from],splitParts(split),true);
    if(!diff.modules_split.length) {
      for (const rename of diff.modules_renamed) pair([rename.from],[rename.to]);
      for (const key of diff.modules_removed) if(!seenBase.has(key)) pair([key],[]);
      for (const key of diff.modules_added) if(!seenHead.has(key)) pair([],[key]);
    }
    cohesion.append(compare);
    const others=[...changed].sort(cmp).filter(k => (B.modules.has(k) && !seenBase.has(k)) || (H.modules.has(k) && !seenHead.has(k)));
    function compositionChanged(before,after) {
      const signature=m => (m?.methods ?? []).map(f => [fold(f.name),f.export]).sort((a,b) => cmp(a[0],b[0]));
      return JSON.stringify(signature(before)) !== JSON.stringify(signature(after));
    }
    const otherBlock=details("Other changed modules ("+others.length+")",others.length,() => {
      const body=el("tbody");
      for(const key of others) {
        const before=B.modules.get(key),after=H.modules.get(key),was=B.stats.get(key),now=H.stats.get(key);
        const delta=field => (was?.[field] ?? "—")+" → "+(now?.[field] ?? "—");
        const changedMethods=compositionChanged(before,after);
        const changedFields=[["lines","lines"],["methods","methods"],["ce","Outgoing coupling"],["ca_files","Incoming coupling (files)"],["ca_sites","Incoming coupling (sites)"],["topic_count","topics"]].filter(([field]) => was?.[field] !== now?.[field]).map(([field,label]) => label+" "+delta(field));
        const bodies=diff.body_changes?.[key] ?? 0;
        if(bodies) changedFields.push("body changed: "+count(bodies,"method"));
        const nested=changedMethods||bodies ? details(changedMethods ? "Method list" : "Changed methods",1,() => {const host=el("div");pair(before ? [key] : [],after ? [key] : [],false,host);return host;}) : null;
        body.append(el("tr", {},el("td", {},moduleButton(key,after ? H : B)),["lines","methods","ce","ca_files"].map(field => el("td", {},["lines","ce"].includes(field)&&after&&now ? evaluated(after,now,field,H) : delta(field))),
          el("td", {},changedMethods ? "Method list changed. " : "",changedFields.join(", ") || "Code or call sites changed",nested)));
      }
      return el("div", {class:"scroll"},el("table", {class:"other-modules"},el("thead", {},el("tr", {},["Module","Lines","Methods","Outgoing coupling","Incoming coupling (files)","What changed"].map(text => el("th", {text})))),body));
    },false);
    if(others.length) otherBlock.firstElementChild.textContent="Other changed modules ("+others.length+")";
    cohesion.append(otherBlock,brickLegend());
    const coupling = section("Coupling","File → calls → module. Cell shading shows the call site count without a rating. Hover for file:line and method. Click to pin the list. Totals cover the calls shown.");
    coupling.append(el("div", {class:"deps"},el("div", {class:"dep-card",text:"Outgoing coupling counts the modules a module depends on. Colors follow the active report thresholds."}),el("div", {class:"dep-card in",text:"Incoming coupling counts caller files and their call sites without rating them."})));
    const matrixHost=el("div", {class:"diff-matrices"});
    const allInput=el("input", {type:"checkbox",id:"all-changed",name:"all-changed","aria-label":"All changed modules"});
    function drawMatrices() {
      matrixHost.replaceChildren();
      if(diff.modules_split.length && !allInput.checked) {
        for(const split of diff.modules_split) {
          const host=el("div", {class:"split-matrices"});matrixHost.append(host);
          matrices(host,[{side:B,title:"BEFORE"},{side:H,title:"AFTER"}],new Set([split.from,...splitParts(split)]),split);
        }
      } else matrices(matrixHost,[{side:B,title:"BEFORE"},{side:H,title:"AFTER"}],changed);
    }
    if(diff.modules_split.length) coupling.append(el("label", {class:"matrix-mode"},allInput,"All changed modules"));
    allInput.addEventListener("change",drawMatrices);
    coupling.append(matrixHost);drawMatrices();
    coupling.append(el("div", {class:"legend",text:"Cell shading: 1 / 2–3 / 4–6 / 7+ sites. Incoming coupling by file: under a quarter / at least a quarter / at least half / all caller files in the snapshot. Yellow 3+ applies to the caller file. White 0 means no production calls."}));
    findings();checks();
    const secondary=el("details", {class:"details secondary"},el("summary", {text:"Change details"}));
    app.append(secondary);secondaryHost=secondary;
    const functions = section("Functions by module","Methods, declaration lines and reference sites from snapshots, including tests and internal calls. The report excludes 1C test scenarios and results.");
    for (const side of [B,H]) {
      const modules = side.snapshot.modules.filter(m => changed.has(m.key));
      functions.append(el("h3", {text:side === B ? "BEFORE" : "AFTER"}),modules.length ? el("div", {},modules.map(m => details(name(m.key,side),m.methods.length,() => methodsTable(m,side)))) : empty());
    }
    secondary.append(functions);
    const changes = section("Changes","Modules, methods, edges and sites from the comparison.");
    secondary.append(changes);
    for (const [title,items,render] of [
      ["Added modules",diff.modules_added,k => moduleButton(k,H)],
      ["Removed modules",diff.modules_removed,k => moduleButton(k,B)],
      ["Changed modules",diff.modules_changed,k => moduleButton(k,H)],
      ["Renamed modules",diff.modules_renamed,r => el("span", {},moduleButton(r.from,B)," → ",moduleButton(r.to,H))],
      ["Split modules",diff.modules_split,s => `${name(s.from,B)} → ${s.into.map(k => name(k,H)).join(", ")} · ${count(s.methods,"method")}`],
      ["Moved methods",diff.methods_moved,m => `${name(m.from,B)}.${m.method} → ${name(m.to,H)}.${m.to_method} · ${basis[m.basis]}`],
      ["New edges",diff.edges_added,e => `${name(e.from,H)} → ${name(e.to,H)} · ${count(e.sites,"site")}`],
      ["Removed edges",diff.edges_removed,e => `${name(e.from,B)} → ${name(e.to,B)} · ${count(e.sites,"site")}`],
      ["Calls to removed targets",diff.removed_calls,c => `${c.file}:${c.line} ${c.label} · ${{module:"module removed",method:"method removed",export_removed:"no longer exported"}[c.kind]}`],
      ["Exported interface changes",diff.exports_changed,features.exportChange]
    ]) changes.append(details(title,items.length,() => paged(items,render)));
    changes.append(details("New sites",diff.sites_added.length,() => sitesList(diff.sites_added,H)),details("Removed sites",diff.sites_removed.length,() => sitesList(diff.sites_removed,B)),
      details("New cycles",diff.cycles_added.length,() => cyclesList(diff.cycles_added,H)),details("Removed cycles",diff.cycles_removed.length,() => cyclesList(diff.cycles_removed,B)));
    changes.append(details("Metric changes and neighbors",diff.metric_deltas.length,() => paged(diff.metric_deltas,d => {
      const relation = {added:"added",removed:"removed",renamed:"renamed",changed:"changed",neighbor:"neighbor"};
      const side=d.head_module ? H : B, module=side.modules.get(d.head_module ?? d.base_module), stats=d.head ?? d.base;
      return el('span',{},name(d.head_module ?? d.base_module,side)+' · '+relation[d.relation]+' · ',
        [["lines","Lines"],["methods","Methods"],["exports","Exports"],["ce","Outgoing coupling"],["ca_files","Incoming coupling (files)"],["ca_sites","Incoming coupling (sites)"],["instability","Instability"],["lcom4","Cohesion"],["topic_count","Topics"]].map(([k,label],i)=>[
          i ? ' · ' : '',label+': ',['lines','ce','lcom4'].includes(k)&&module&&stats ? evaluated(module,stats,k,side) :
          k==='instability' ? formatInstability(d.head?.[k])+(d.base?.[k]!==d.head?.[k]?' (was '+formatInstability(d.base?.[k])+')':'') :
          (d.base?.[k] ?? '—')+' → '+(d.head?.[k] ?? '—') ]));
    })));
  }
  function projectPage() {
    const host = section("All modules","Search, filters and sorting apply to the whole list. The table loads 100 rows at a time. Opening module details builds the matrix.");
    projectHost=host;
    const search = el("input", {id:"module-search",name:"module-search",type:"search",placeholder:"Search by name","aria-label":"Search by name"});
    function select(id,label,values) {
      const node = el("select", {id,name:id,"aria-label":label},el("option", {value:"",text:`${label}: all`}),values.map(([value,text]) => el("option", {value,text})));
      return node;
    }
    const project = select("module-project","Project",[...new Set(R.head.modules.map(m => m.project))].sort(cmp).map(p => [p,p]));
    const kind = select("module-kind","Kind",[...new Set(R.head.modules.map(m => m.kind))].sort(cmp).map(k => [k,kinds[k]]));
    const belonging = select("module-belonging","Ownership",[["own","Own"],["adopted","Adopted"]]);
    const checks = ["Over threshold","In cycle","Has exports with no calls","Hotspot","Pain zone","Has tasks"].map((label,i) => ({label,node:el("input", {type:"checkbox",id:`module-filter-${i}`,name:`module-filter-${i}`,"aria-label":label})}));
    const status = el("div", {class:"status",role:"status","aria-live":"polite"});
    const toolbar = el("div", {class:"toolbar"},search,project,kind,belonging,checks.map(c => el("label", {},c.node,c.label)));
    const columns = [["name","Module"],["project","Project"],["kind","Kind"],["belonging","Ownership"],["lines","Lines"],["methods","Methods"],["exports","Exports"],["ce","Outgoing coupling"],["ca_files","Incoming coupling (files)"],["ca_sites","Incoming coupling (sites)"],["instability","Instability"],["lcom4","Cohesion"],["topic_count","Topics"],["commits","Changes"],["tasks","Tasks"],["wide_commit_share","Wide commits, %"],["hotspot","Hotspot"],["pain","Pain zone"]];
    const headRow = el("tr"), body = el("tbody"), more = button("Show more",append);
    const table = el("table", {class:"project-table"},el("thead", {},headRow),body);
    let rows = [], offset = 0, sortKey = "name", ascending = true, scheduled = false;
    const value = (m,key) => key === "kind" ? kinds[m.kind] : key === "belonging" ? (m.belonging === "own" ? "Own" : "Adopted") :
      ["hotspot","pain"].includes(key) ? features.historyScore(m.key,key) : key === "name" ? name(m.key) : key === "project" ? m.project : ["commits","tasks","wide_commit_share"].includes(key) ? features.historyOf(m.key)?.[key] ?? null : H.stats.get(m.key)?.[key] ?? null;
    columns.forEach(([key,label]) => {
      const th = el("th", {"aria-sort":key === "name" ? "ascending" : "none"});
      const btn = button(label,() => {ascending=sortKey === key ? !ascending : ["name","project","kind","belonging"].includes(key);sortKey=key;draw();},"sort");
      th.append(btn);headRow.append(th);
    });
    function append() {
      const fragment = document.createDocumentFragment();
      for (const m of rows.slice(offset,offset+100)) {
        const stats = H.stats.get(m.key);
        fragment.append(el("tr", {},columns.map(([key]) => {
          let content = value(m,key);
          if (key === "name") content = moduleButton(m.key);
          else if (key === "kind") content = kinds[m.kind];
          else if (key === "belonging") content = m.belonging === "own" ? "Own" : "Adopted";
          else if (["ce","lcom4","lines"].includes(key) && stats && stats[key]!=null) content = evaluated(m,stats,key,H);
          else if (["hotspot","pain"].includes(key)) {const h=features.historyOf(m.key);content=h ? h[key] ? "yes" : "no" : "—";}
          else if (key === "instability" && content!=null) content=formatInstability(content);
          else if (key === "wide_commit_share" && content!=null) content=formatDecimal(content*100,1);
          else if (["ca_files","ca_sites"].includes(key) && stats) content = el("span", {class:`neutral nb${key === "ca_files" ? fileLevel(stats.ca_files,H.callerFiles) : siteLevel(stats.ca_sites)}`,text:stats[key]});
          else if (key === "topic_count" && stats && ["settings","split","regions"].includes(stats.topic_source) && exceeds(stats.topic_count,threshold(m,"topics"))) content = el("span", {class:"hatch",text:stats.topic_count});
          return el("td", {class:columns.findIndex(c => c[0] === key) >= 4 ? "number" : ""},content ?? "—");
        })));
      }
      body.append(fragment);
      if (!rows.length) body.append(el("tr", {},el("td", {colspan:columns.length,class:"empty-note",text:"No matches"})));
      offset = Math.min(offset+100,rows.length);
      more.hidden = offset >= rows.length;
      status.textContent = `Showing ${offset} of ${rows.length} · total ${R.head.modules.length}`;
    }
    function draw() {
      const query = fold(search.value.trim());
      rows = R.head.modules.filter(m => {
        const stats = H.stats.get(m.key);
        return (fold(name(m.key)).includes(query) || fold(m.name).includes(query)) && (!project.value || m.project === project.value) &&
          (!kind.value || m.kind === kind.value) && (!belonging.value || m.belonging === belonging.value) &&
          (!checks[0].node.checked || over(m,stats)) && (!checks[1].node.checked || cycleModules.has(m.key)) &&
          (!checks[2].node.checked || stats?.unused_exports.length > 0) &&
          (!checks[3].node.checked || features.historyOf(m.key)?.hotspot) && (!checks[4].node.checked || features.historyOf(m.key)?.pain) &&
          (!checks[5].node.checked || features.historyOf(m.key)?.tasks>0);
      });
      rows.sort((a,b) => {
        const av = value(a,sortKey), bv = value(b,sortKey);
        if((av === null) !== (bv === null)) return av === null ? 1 : -1;
        const order = av === null ? 0 : typeof av === "number" ? av-bv : typeof av === "bigint" ? cmp(av,bv) : cmp(fold(av),fold(bv));
        return (ascending ? order : -order) || (["hotspot","pain"].includes(sortKey) ? cmp(a.key,b.key) : cmp(fold(name(a.key)),fold(name(b.key)))) || cmp(a.key,b.key);
      });
      [...headRow.children].forEach((th,i) => th.setAttribute("aria-sort",columns[i][0] === sortKey ? (ascending ? "ascending" : "descending") : "none"));
      body.replaceChildren();offset=0;append();
    }
    function schedule() {if (!scheduled) {scheduled=true;requestAnimationFrame(() => {scheduled=false;draw();});}}
    for (const node of [search,project,kind,belonging,...checks.map(c => c.node)]) node.addEventListener(node === search ? "input" : "change",schedule);
    host.append(toolbar,ceLegend(),status,el("div", {class:"table-viewport"},table),more);
    draw();
    graphLists(section("Project graph","Cycles, exceeded thresholds and direction of stable dependencies."));
  }
  function queryPage() {
    const q = R.query;
    if (!q) {section("Selection unavailable","Query result missing.");return;}
    const directions = {callers:"callers",callees:"callees",both:"both directions"};
    const host = section("Traversal tree",`Masks: ${q.masks.join(", ")} · direction: ${directions[q.direction]} · depth: ${q.depth}. Click to expand a branch. Repeated nodes on the current path are marked and cannot expand.`);
    const identity = n => JSON.stringify([n.module,n.method === null ? null : fold(n.method)]);
    const matches = (n,module,method) => n.module === module && (n.method === null || fold(n.method) === fold(method ?? ""));
    function neighbors(parent) {
      const found = new Map();
      for (const e of q.sites) {
        const to = internal(e);
        if (!to) continue;
        const add = (module,method,direction) => {
          const child = q.nodes.find(n => matches(n,module,method));
          if (child) {
            const key=JSON.stringify([identity(child),direction,e.from_module,e.from_method,to.module,to.method]);
            const previous=found.get(key);
            found.set(key,{child,direction,edge:e,sites:(previous?.sites ?? 0)+1});
          }
        };
        if (q.direction !== "callers" && matches(parent,e.from_module,e.from_method)) add(to.module,to.method,"callees");
        if (q.direction !== "callees" && matches(parent,to.module,to.method)) add(e.from_module,e.from_method,"callers");
      }
      return [...found.values()].sort((a,b) => cmp(identity(a.child),identity(b.child)) || cmp(a.direction,b.direction));
    }
    function branch(n,path,depth = 0,direction = null,edge = null,sites = 0) {
      const key = identity(n), repeat = path.has(key);

      const endpoint=(module,method) => `${name(module)}.${method ?? "module body"}`;
      const from=edge && endpoint(edge.from_module,edge.from_method), to=edge && endpoint(internal(edge).module,internal(edge).method);
      const edgeLabel=edge ? (direction === "callers" ? `${to} called by ${from}` : `${from} calls ${to}`)+` (${count(sites,"site")})` : `${name(n.module)}${n.method ? `.${n.method}` : ""}`;
      const title = `${edgeLabel} · depth ${depth}${repeat ? " · repeated on path" : ""}`;
      if (repeat || depth >= q.depth) return el("li", {text:title});
      const node = el("details", {},el("summary", {text:title}));
      node.addEventListener("toggle", () => {
        if (!node.open || node.dataset.loaded) return;
        node.dataset.loaded="true";
        const nextPath = new Set([...path,key]);
        const children = neighbors(n);
        node.append(children.length ? paged(children,c => branch(c.child,nextPath,depth+1,c.direction,c.edge,c.sites)) : empty());
      });
      return el("li", {},node);
    }
    host.append(el("div", {class:"query-tree"},el("ul", {},q.roots.map(n => branch(n,new Set())))));
    host.append(details("All result nodes",q.nodes.length,() => paged(q.nodes,n => `${name(n.module)}${n.method ? `.${n.method}` : ""} · depth ${n.depth}`)));
    if (q.sites.length) section("Selected sites","All reference kinds in the query result, with distinct internal and external targets.").append(sitesList(q.sites));
  }
  function findings() {
    if (R.mode === "query") return;
    const host = section("Findings by severity","The analyzer supplies severity levels and messages.");
    if(R.mode === "diff") host.append(el("p",{class:"lead findings-note",text:"The MR comment groups findings by cause, so it may have fewer items than this list."}));
    if(!R.findings.length) host.append(el("p",{class:"empty-note",text:"No findings."}));
    for (const level of ["block","warn","info"]) {
      const items = R.findings.filter(f => f.level === level);
      host.append(details(levels[level],items.length,() => paged(items,features.finding)));
    }
  }
  function checks() {
    if(R.mode==='query'||!R.checks.length) return;
    const host=section('Passed checks','Checks the analyzer performed.');host.id='checks';
    host.append(paged(R.checks,c=>el('span',{class:'check',text:c.text})));
  }
  function settingsTable(settings) {

    const rows=[];
    function visit(value,key) {
      if (value && typeof value === "object" && Object.keys(value).length) {
        Object.keys(value).sort(cmp).forEach(k => visit(value[k],key ? `${key}.${k}` : k));
      } else rows.push(el("tr", {},el("th", {scope:"row",text:key}),el("td", {text:value === null ? "unset" : typeof value === "boolean" ? (value ? "yes" : "no") : typeof value === "object" ? "no entries" : typeof value === "number" ? String(value) : value})));
    }
    visit(settings,"");
    return el("div", {class:"scroll"},el("table", {class:"settings-table"},el("thead", {},el("tr", {},el("th", {text:"Key"}),el("th", {text:"Value"}))),el("tbody", {},rows)));
  }
  function provenance() {
    const host = section("Data sources and unresolved references","Edge sources, discrepancies and limits of static analysis. The graph and Outgoing coupling exclude dynamic calls. Click to expand lists.",secondaryHost ?? app);
    for (const side of [B,H].filter(Boolean)) {
      const s = side.snapshot;
      const p=s.provenance, counts=p.sources, explained=new Map(Object.entries(p.explained));
      const unresolved=p.discrepancies, external=p.external;
      function limited(title,total,items,render) {
        return details(title,total,() => el("div", {},render(items),total > items.length && el("p", {class:"muted",text:`${total-items.length} more, see architecture.json for the full list`})));
      }
      const col = el("div", {},el("h3", {text:side === B ? "BEFORE" : R.mode === "diff" ? "AFTER" : "Revision"}),
        el("div", {class:"source-grid"},[["BSL LS only",counts.lsp],["Built-in parser only",counts.own],["Both sources",counts.both]].map(([label,n]) => el("div", {},label,el("strong", {text:` · ${n}`})))));
      col.append(details("Discrepancies by kind",Object.values(p.kinds).reduce((a,b)=>a+b,0),() => paged(Object.entries(p.kinds),([kind,count]) => `${kind} · ${count}`)),
        details("Explained discrepancies by kind",[...explained.values()].reduce((a,b)=>a+b,0),() => paged([...explained].sort((a,b) => cmp(a[0],b[0])),([type,count]) => `${type} · ${count}`)),
        limited("Unexplained discrepancies",p.discrepancies_total,unresolved,items => paged(items,d => `${d.file}:${d.line}:${d.col} · ${d.kind} · ${d.target_module ?? ""}.${d.target_method ?? ""} · ${d.detail}`)),
        limited("Unresolved by static analysis",p.unresolved_total,p.unresolved,items => paged(items,u => `${u.file}:${u.line} · ${({common_module_accessor:"module lookup by name",eval:"Eval",execute:"Execute"})[u.kind]} · ${u.accessor ?? ""} · literal module name: ${u.literal_module ?? "unset"}`)),
        limited("External dependencies · sites",p.external_total,external,items => sitesList(items,side)),
        limited("Unparsed files",p.unparsed_total,p.unparsed,items => paged(items,u => `${u.file}${u.line === null ? "" : `:${u.line}`} · ${u.reason}`)),
        el("p", {class:"muted",text:`Unclassified receivers: ${s.unclassified_receivers}. These references do not count as confirmed dependencies.`}));
      col.prepend(el("p", {class:"repository-totals muted",text:"Entire repository: "+count(s.totals.modules,"module")+", "+count(s.totals.lines,"line")+", "+count(s.totals.methods,"method")+", "+count(s.totals.working_sites,"site")+" between production modules."}));
      host.append(col);
    }
    host.append(el("h3", {text:"Tools and settings"}),el("p", {text:`Analyzer ${R.tool.analyzer_version}, BSL LS ${R.tool.bsl_ls_version}, Java ${R.tool.java_version}. Settings: ${R.settings.file ?? "built-in defaults"}.`}),
      details("Non-default settings",R.settings.deviations.length,() => paged(R.settings.deviations,d => `${d.key}: ${d.default} → ${d.value}`)),
      details("Effective settings",Object.keys(R.settings.effective).length,() => settingsTable(R.settings.effective)));
  }
  header();
  if (R.mode === "diff") diffPage();
  else if (R.mode === "project") projectPage();
  else queryPage();
  cardHost = el("section", {class:"fig card",hidden:true,"aria-label":"Module details"});
  app.append(cardHost);
  if (R.mode !== "diff") {findings();checks();}
  features.render();
  provenance();
})();
