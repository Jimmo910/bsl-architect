// Build lists in batches when full report sections open.
function createSections({R,H,B,el,section,paged,details,name,moduleButton,fold,count}) {
  // For b = 1, a is a precomputed share. Otherwise use integer counts.
  // Both formulas agree for integer a and b = 1.
  const percent=(a,b)=>b===1 ? formatShare(a) : b ? formatRatio(a,b) : '—';
  const degree=value=>formatDecimal(value,2);
  const note=text=>el('p',{class:'empty-note',text});
  const component=k=>R.labels.components[k] ?? 'No subsystem specified';
  const list=(host,title,items,render,reason)=>host.append(items.length ? details(title,items.length,()=>paged(items,render)) : note(reason));
  const site=s=>`${s.file}:${s.line}`;
  const inst=n=>formatInstability(n);
  const hookNames={before:'Before',after:'After',around:'Around',change_and_validate:'ChangeAndValidate'};
  const visibility={public:'public interface',internal:'internal interface',private:'private',other:'outside standard regions',none:'no region'};
  const contexts={server:'AtServer',server_no_context:'AtServerNoContext',client:'AtClient',client_at_server:'AtClientAtServer',client_at_server_no_context:'AtClientAtServerNoContext',unspecified:'unset'};
  // Follow Rust key ordering by Unicode scalar values instead of UTF-16 units.
  function keyOrder(a,b) {
    const left=Array.from(a,c=>c.codePointAt(0)),right=Array.from(b,c=>c.codePointAt(0));
    for(let i=0;i<Math.min(left.length,right.length);i++) if(left[i]!==right[i]) return left[i]-right[i];
    return left.length-right.length;
  }
  function chainText(root,side) {
    const cycles=new Map((side.metrics?.cycles??[]).flatMap(c=>c.modules.map(k=>[k,c.modules])));
    const seen=new Set(),parts=[];
    for(let key=root;key!=null&&!seen.has(key);key=side.stats.get(key)?.depth_next??side.metrics.chain_next?.[key]) {
      seen.add(key);
      const members=cycles.get(key);
      if(members) {
        const sorted=[...members].sort(keyOrder);
        parts.push('cycle: '+sorted.slice(0,3).map(k=>name(k,side)).join(', ')+(sorted.length>3 ? ' and '+(sorted.length-3)+' more' : ''));
      } else parts.push(name(key,side));
    }
    return parts.join(' → ');
  }
  const envyText=e=>`${e.label} (line ${e.line}) → ${name(e.target)}: sites ${e.sites}, internal ${e.internal_sites}`;
  const serverText=s=>`${s.label} (line ${s.line}): server calls ${s.sites}, in loops ${s.in_loop}`;
  function methodTip(m,module,side=H) {
    const params=(m.parameters??[]).map(p=>(p.by_value ? 'Val ' : '')+p.name+(p.default==null ? '' : ' = '+p.default)).join(', ');
    const stats=side.stats.get(module?.key),envy=(stats?.envy??[]).filter(e=>e.line===m.name_line);
    const h=module&&historyOf(module.key),callers=module&&m.export ? methodCallers(module,m,side) : null;
    return `${m.label ?? m.name}(${params})\nRegions: ${(m.regions??[]).join(' / ') || 'none'}\nVisibility: ${visibility[m.visibility] ?? 'no region'}\nComplexity: ${m.complexity ?? 0}`+(m.base_complexity==null?'':` (was ${m.base_complexity}, change ${m.complexity-m.base_complexity>0?'+':''}${m.complexity-m.base_complexity})`)+`\nContext: ${contexts[m.context] ?? 'unset'}`+
      envy.map(e=>'\nFeature envy: '+envyText(e)).join('')+
      (callers==null?'':`\nShotgun surgery: caller modules ${callers}, wide commits: ${h ? percent(h.wide_commit_share,1) : 'history unavailable'}`)+
      (m.hook ? `\nInterceptor: ${hookNames[m.hook.kind]}, target: ${m.hook.target ?? 'unset'}`+(m.hook.kind==='around'&&!m.hook.proceeds ? '\ninterceptor without ProceedWithCall' : '') : '');
  }
  const callerIndexes=new WeakMap();
  function methodCallers(module,method,side) {
    if(!callerIndexes.has(side)) {
      const index=new Map();
      for(const e of side.snapshot.edges) {
        const target=e.to.internal;
        if(!['call','by_name'].includes(e.kind)||!target||e.from_module==null||e.from_module===target.module) continue;
        const key=JSON.stringify([target.module,fold(target.method)]);
        if(!index.has(key))index.set(key,new Set());index.get(key).add(e.from_module);
      }
      callerIndexes.set(side,index);
    }
    return callerIndexes.get(side).get(JSON.stringify([module.key,fold(method.name)]))?.size??0;
  }
  const histories=new Map((R.history?.modules??[]).map(m=>[m.module,m]));
  const historyKeys=new Map((R.diff?.modules_renamed??[]).map(m=>[m.to,m.from]));
  function historyOf(key) {return histories.get(historyKeys.get(key)??key);}
  const historyRisk=(h,kind)=>h ? BigInt(h.commits)*BigInt(kind==='hotspot' ? h.lines : h.ca_files) : 0n;
  const historyScore=(key,kind)=>{const h=historyOf(key);return h ? historyRisk(h,kind) : null;};
  const historyOrder=kind=>(a,b)=>{const av=historyRisk(a,kind),bv=historyRisk(b,kind);return (av<bv?1:av>bv?-1:0)||(a.module<b.module?-1:a.module>b.module?1:0);};
  function moduleInfo(host,module,stats,side) {
    host.append(el('h3',{text:'Caller groups and export usage'}));
    list(host,'Caller groups',stats?.caller_groups??[],g=>el('div',{},
      `Exports: ${(g.method_labels??g.methods).join(', ')} · ${g.methods.length} / ${stats.exports} (${percent(g.methods.length,stats.exports)})`,
      paged(g.callers,k=>moduleButton(k,side))), 'No production caller groups.');
    const t=R.settings.effective.thresholds;
    host.append(el('p',{class:stats?.god ? 'god-marker' : '',text:`${stats?.god ? 'Overloaded module' : 'Overload metrics'}: lines ${stats?.lines ?? 0} (threshold > ${t.god_lines}), exports ${stats?.exports ?? 0} (threshold ≥ ${t.god_exports}), Cohesion ${stats?.lcom4 ?? 0} (threshold ≥ ${t.god_cohesion}), Outgoing coupling ${stats?.ce ?? 0} (threshold ≥ ${t.god_ce}).`}),
      el('p',{text:`Topic source: ${({settings:'settings',split:'split',regions:'interface areas',lcom4:'Cohesion groups'})[stats?.topic_source] ?? 'none'}`}),
      el('h3',{text:'Data objects'}),(module.data_objects??[]).length ? paged(module.data_objects,o=>o) : note('No data object references.'));
    const h=historyOf(module.key);
    host.append(el('h3',{text:'Module history'}), h ? el('p',{text:`Changes: ${h.commits}, tasks: ${h.tasks}, wide commits: ${percent(h.wide_commit_share,1)}${h.hotspot ? ', hotspot' : ''}${h.pain ? ', pain zone' : ''}.`}) : note(R.history_note ?? 'No history for this module.'));
    host.append(el('h3',{text:'Server interface'}),module.common?.server_call ? el('p',{class:'server-api',text:`Server call: yes, privileged: ${module.common.privileged ? 'yes' : 'no'}, exported production entry points: ${module.role==='production'&&module.kind==='common_module' ? stats?.exports ?? 0 : 0}.`}) : note('The "Server call" flag is off.'));
    if(stats) {
      host.append(el('h3',{text:'Reference metrics'}),el('p',{class:'reference-depth',text:`Depth: ${stats.depth}, chain: ${chainText(module.key,side)}.`}));
      list(host,'Feature envy candidates',stats.envy,envyText,'No feature envy candidates.');
      list(host,'Server calls',stats.server_calls,serverText,'No client methods with server calls.');
      if(module.kind==='common_module'&&module.common?.server_call) host.append(el('p',{class:'pass-through',text:`Server entry points that forward calls: ${stats.pass_through} / ${stats.exports}.`}));
    }
  }
  function reference() {
    const host=section('Reference metrics','Metrics for exploring dependencies and server communication.');host.id='reference';
    if(R.mode==='query') {
      list(host,'Query roots',R.query.reference,r=>el('div',{},`${r.label}: depth ${r.depth}, caller modules ${r.callers}, wide commits: ${r.wide_commit_share==null ? 'history unavailable' : percent(r.wide_commit_share,1)}, chain: `,prose(r.chain_parts),paged(r.envy,envyText)),'No query roots.');
      return;
    }
    const stats=[...H.stats.values()],working=stats.filter(m=>H.modules.get(m.module)?.role==='production');
    const nonRepresentatives=new Set((H.metrics.cycles??[]).flatMap(c=>{const first=[...c.modules].sort(keyOrder)[0];return c.modules.filter(k=>k!==first);}));
    list(host,'Feature envy candidates',working.flatMap(m=>m.envy),envyText,'No feature envy candidates.');
    list(host,'Chain depth',working.filter(m=>!nonRepresentatives.has(m.module)).sort((a,b)=>b.depth-a.depth||keyOrder(a.module,b.module)),m=>`${name(m.module)}: depth ${m.depth}, chain: ${chainText(m.module,H)}`,'No production modules for depth calculation.');
    list(host,'Server calls',working.flatMap(m=>m.server_calls).filter(s=>s.sites>0),serverText,'No client methods with server calls.');
    const servers=working.filter(m=>{const module=H.modules.get(m.module);return module?.belonging==='own'&&module.common?.server_call;});
    list(host,'Server call forwarding',[...servers].sort((a,b)=>b.lines-a.lines||keyOrder(a.module,b.module)),m=>`${name(m.module)}: lines ${m.lines}, server entry points forwarding calls ${m.pass_through} / ${m.exports} (${percent(m.pass_through,m.exports)})`,'No common modules have the "Server call" flag.');
    const exports=[...H.modules.values()].filter(module=>module.role==='production'&&module.belonging==='own').flatMap(module=>(module.methods??[]).filter(m=>m.export).map(method=>({module,method,callers:methodCallers(module,method,H),share:historyOf(module.key)?.wide_commit_share})));
    exports.sort((a,b)=>b.callers-a.callers||(b.share??-1)-(a.share??-1)||keyOrder(a.method.label,b.method.label)||keyOrder(a.module.key,b.module.key)||a.method.name_line-b.method.name_line);
    list(host,'Shotgun surgery: exported declarations',exports,({method,callers,share})=>`${method.label} (line ${method.name_line}): caller modules ${callers}, wide commits: ${share==null ? 'history unavailable' : percent(share,1)}`,'No exported declarations.');
    list(host,'Overloaded modules',stats.filter(m=>m.god),m=>`${name(m.module)}${H.modules.get(m.module)?.role==='test'?' · tests':''}: lines ${m.lines}, exports ${m.exports}, Cohesion ${m.lcom4}, Outgoing coupling ${m.ce}`,'No overloaded modules.');
  }
  const placement={container_only:'containers only',adopted_only:'adopted subsystems only',none:'outside subsystems'};
  function placementHint(hint) {
    const basis={name:'by name',mutual:'by mutual calls',group:'belongs to the suggested group'};
    return hint ? `${hint.kind==='existing'?'Add to subsystem':'Suggested subsystem'} ${hint.target ?? 'unspecified'}. Related sites: ${hint.sites}${hint.basis ? ', basis: '+(basis[hint.basis] ?? 'unspecified') : ''}.` : 'No clear candidate. Choose a subsystem based on the purpose of the object.';
  }
  function componentPart(objects,index,users=[]) {
    return el('div',{class:'component-part'},`Part ${index+1}, objects ${objects.length}: `,paged(objects,o=>o),users.length ? el('div',{class:'group-users'},'Used by: ',paged(users,u=>`${component(u.component)}: sites ${u.sites}`)) : null);
  }
  function componentQuality(host) {
    const c=R.components;
    list(host,'Component parts - mixed subsystem',[...c.components].sort((a,b)=>Number(b.mixed)-Number(a.mixed)||keyOrder(a.key,b.key)),m=>el('article',{'data-component':m.key},el('h3',{text:component(m.key)}),el('p',{class:'quality-markers',text:`Mixed subsystem: ${m.mixed?'yes':'no'}. High module share: ${m.dump?'yes':'no'}. Share: ${percent(m.share,1)}.`}),m.separate_users ? el('p',{class:'separate-users',text:'Different subsystems use different parts. Consider separating them.'}) : null,m.groups.length ? paged(m.groups,(g)=>{const i=m.groups.indexOf(g);return componentPart(g,i,m.group_users?.[i]);}) : note('No objects with modules to partition.')),'No components to partition.');
    list(host,'Containers',c.containers,m=>el('article',{'data-container':m.key},el('h3',{text:component(m.key)}),el('p',{text:`Objects only in this container: ${m.direct_objects.length}. Module share: ${percent(m.share,1)}. High module share: ${m.dump?'yes':'no'}.`}),m.direct_objects.length ? paged(m.direct_objects,o=>o) : note('No objects assigned only to this container.')),'No own containers.');
    list(host,'Objects without components',c.unplaced,o=>el('div',{class:'unplaced-object'},el('span',{text:`${o.object} · ${placement[o.placement]}${o.placement==='container_only'&&o.containers.length ? ': '+o.containers.join(', ') : ''}. `}),el('span',{class:'placement-hint',text:placementHint(o.hint)})),'All required objects have components or are excluded by settings.');
    list(host,'Suggested subsystems',c.suggestions,s=>el('article',{class:'subsystem-suggestion'},el('h3',{text:s.name}),el('p',{text:`Basis: ${s.basis==='name_stem'?'shared name stem':'mutual calls'}. Shared callers: ${s.shared_callers}, internal sites: ${s.internal_sites}, objects: ${s.objects.length}.`}),paged(s.objects,o=>o),s.current.length ? el('p',{text:'Current components: '+s.current.map(component).join(', ')}) : note('Objects in this group have no components yet.')),'No groups qualify for new subsystems.');
  }
  function subsystems() {
    const c=R.components;
    const host=section('Subsystems','Coverage and dependencies of own components.');host.id='subsystems';
    const cov=c.coverage;
    if (!cov.subsystems) host.append(note('No own subsystems.'));
    host.append(el('p',{class:'coverage',text:`Subsystems: ${cov.subsystems}, components: ${cov.components}, containers: ${cov.containers}. Objects in own subsystems: ${cov.objects_in_own} / ${cov.objects} (${percent(cov.objects_in_own,cov.objects)}), in components: ${cov.objects_placed} / ${cov.objects}, in multiple components: ${cov.objects_multi}, only in containers: ${cov.objects_container_only}, only in adopted subsystems: ${cov.objects_adopted_only}, outside subsystems: ${cov.objects_none}. Modules in own subsystems: ${cov.modules_in_own} / ${cov.modules}, in components: ${cov.modules_placed} / ${cov.modules} (${percent(cov.modules_placed,cov.modules)}), in multiple components: ${cov.modules_multi}.`}));
    list(host,'Component metrics',c.components,m=>`${component(m.key)}: objects ${m.objects}, modules ${m.modules}, lines ${m.lines}, Outgoing coupling ${m.ce}, Incoming coupling ${m.ca}, Instability ${inst(m.instability)}`,'No components for the matrix.');
    if(c.components.length) host.append(details('Component dependency matrix',c.components.length,()=>{
      const keys=c.components.map(m=>m.key), edgeMap=new Map(c.edges.map(e=>[JSON.stringify([e.from,e.to]),e]));
      const wrap=el('div',{class:'scroll'}),table=el('table',{class:'component-matrix'}),body=el('tbody');
      let rowOffset=0,colPage=0;
      const draw=()=>{
        const cols=keys.slice(colPage*30,(colPage+1)*30);
        table.replaceChildren(el('thead',{},el('tr',{},el('th',{text:'Calls →'}),cols.map(k=>el('th',{text:component(k)})))),body);body.replaceChildren();rowOffset=0;append();
      };
      const append=()=>{
        const cols=keys.slice(colPage*30,(colPage+1)*30);
        keys.slice(rowOffset,rowOffset+50).forEach(from=>body.append(el('tr',{},el('th',{text:component(from)}),cols.map(to=>{
          const edge=edgeMap.get(JSON.stringify([from,to]));
          const mutual=c.mutual.some(([a,b])=>a===from&&b===to||a===to&&b===from);
          const cycle=!!edge&&c.cycles.some(keys=>keys.includes(from)&&keys.includes(to));
          const title=edge ? `${edge.module_pairs.map(([a,b])=>name(a)+' → '+name(b)).join('\n')}\nInterface: methods ${edge.used_methods} / ${edge.interface_methods} (${percent(edge.used_methods,edge.interface_methods)}), modules ${edge.used_modules} / ${edge.interface_modules} (${percent(edge.used_modules,edge.interface_modules)})` : 'No dependency';
          return el('td',{'data-from':from,'data-to':to,class:(mutual?'mutual ':'')+(cycle?'cycle':''),title,text:edge?.sites ?? '·'});
        }))));rowOffset=Math.min(keys.length,rowOffset+50);more.hidden=rowOffset===keys.length;
      };
      const more=el('button',{type:'button',text:'More rows'});more.addEventListener('click',append);
      const next=el('button',{type:'button',text:'Next components',hidden:keys.length<=30});next.addEventListener('click',()=>{colPage=(colPage+1)%Math.ceil(keys.length/30);draw();});
      wrap.append(table,more,next);draw();return wrap;
    }));
    list(host,'Mutual dependencies',c.mutual,([a,b])=>`${component(a)} ↔ ${component(b)}`,'No mutual dependencies.');
    list(host,'Component cycles',c.cycles,keys=>keys.map(component).join(', '),'No component cycles.');
    const a=R.settings.effective.architecture;
    const configured=['layers','forbidden','independent','only_through'].some(k=>a?.[k]?.length);
    const violationText=v=>{
      const call=`call from ${name(v.from)} to ${name(v.to)}`;
      if(a.only_through.some(c=>c.name===v.contract)) return `${v.contract}: entry to group ${v.to_group ?? '(unspecified)'} ${v.entry_modules.length ? 'only via '+v.entry_modules.map(key=>name(key)).join(', ') : 'unspecified'} (${call})`;
      const kind=a.layers.some(c=>c.name===v.contract) ? 'layers' : a.independent.some(c=>c.name===v.contract) ? 'independent groups' : 'forbidden direction';
      const direction=v.from_group!=null&&v.to_group!=null ? `${v.from_group} must not call ${v.to_group}` : `direction unspecified (source: ${v.from_group ?? 'unspecified source group'}, target: ${v.to_group ?? 'unspecified target group'})`;
      return `${v.contract}: ${kind}: ${direction} (${call})`;
    };
    list(host,'Contract violations',c.contract_violations,v=>el('div',{},violationText(v),paged(v.sites,site)),configured ? 'No contract violations.' : 'No architecture contracts configured.');
    componentQuality(host);
  }
  function history() {
    const host=section('History','MR analysis uses base history. Project analysis uses head history.');host.id='history';
    const h=R.history;if(!h) {host.append(note(R.history_note ?? 'History unavailable.'));return;}
    host.append(el('p',{class:'history-window',text:`Window: ${h.since} to ${h.until}. Commits touching production modules: ${h.commits_total}, included: ${h.commits_used}, with a task: ${h.commits_with_task}, without a task number: ${percent(h.commits_used-h.commits_with_task,h.commits_used)}.`}));
    const moduleLine=m=>`${name(m.module)}: ${m.activity}, wide commits ${percent(m.wide_commit_share,1)}${m.hotspot ? ', hotspot' : ''}${m.pain ? ', pain zone' : ''}`;
    list(host,'Hotspots',h.modules.filter(m=>m.hotspot).sort(historyOrder('hotspot')),moduleLine,'No hotspots in this window.');
    list(host,'Pain zone',h.modules.filter(m=>m.pain).sort(historyOrder('pain')),moduleLine,'No pain zone modules in this window.');
    const pairLine=p=>`${name(p.a)} ↔ ${name(p.b)}: shared commits ${p.shared}, strength ${degree(p.degree)}, same family: ${p.same_family?'yes':'no'}, same component: ${p.same_component?'yes':'no'}, static link: ${p.static_link?'yes':'no'}${!p.same_family&&!p.static_link ? ', hidden link' : ''}`;
    list(host,'Strong pairs',h.pairs,pairLine,'No strong pairs in this window.');
    list(host,'Strong pairs across families without a static link',h.pairs.filter(p=>!p.same_family&&!p.static_link),pairLine,'No hidden strong pairs.');
    list(host,'Tasks per module',h.modules.filter(m=>m.tasks>0).sort((a,b)=>b.tasks-a.tasks||(a.module<b.module?-1:a.module>b.module?1:0)),moduleLine,'No task numbers in module changes in this window.');
    host.append(el('p',{class:'ccp-share',text:`Co-changes within a component or family: ${h.ccp_inside_share==null?'no strong pairs across objects':percent(h.ccp_inside_share,1)}.`}));
    list(host,'Strong subsystem pairs',h.component_pairs,p=>`${component(p.a)} ↔ ${component(p.b)}: shared commits ${p.shared}, strength ${degree(p.degree)}`,'No strong subsystem pairs in this window.');
    list(host,'Strong module pairs across components',h.pairs.filter(p=>!p.same_component&&!p.same_family&&p.both_placed),pairLine,'No strong module pairs across components.');
    list(host,'Strong module pairs with at least one unplaced object',h.pairs.filter(p=>!p.same_component&&!p.same_family&&!p.both_placed),pairLine,'No strong pairs involving objects without components.');
  }
  function boundaries() {
    const host=section('Interface boundaries','All references including tests and permitted exceptions.');host.id='boundaries';
    const b=R.boundaries;
    const callText=c=>`${name(c.from)} → ${c.module ? R.labels.external[c.module]+"."+c.method : c.method_label} · ${site(c)}${c.test ? ' · tests' : ''}${c.exempt ? ' · allowed: '+c.exempt : ''}`;
    function groups(title,items,key,reason) {
      const groups=new Map();items.forEach(c=>{const k=key(c);if(!groups.has(k))groups.set(k,[]);groups.get(k).push(c);});
      if(!groups.size) {host.append(note(reason));return;}
      // The heading counts both modules (groups) and sites (entries).
      host.append(details(title,count(groups.size,'module')+', '+count(items.length,'site'),()=>paged([...groups],([label,rows])=>details(label,rows.length,()=>paged(rows,callText)))));
    }
    groups('Internal methods of other modules',b.private_calls,c=>name(c.to),'No calls to internal methods of other modules.');
    groups('Internal modules of the base configuration',b.external_internal,c=>R.labels.external[c.module],'No calls to internal modules of the base configuration.');
    groups('Calls to overridable modules',b.overridable_calls,c=>name(c.to),'No unrelated calls to overridable modules.');
    groups('Overridable module dependencies',b.overridable_dependencies,c=>name(c.from),'No unrelated dependencies of overridable modules.');
    list(host,'Overridable modules',b.overridable_modules,k=>moduleButton(k),'No overridable modules.');
    const methodLine=m=>`${m.method_label} · ${site(m)}`;
    list(host,'Invalid overridable method declarations',b.overridable_shape,methodLine,'No invalid declarations.');
    const exports=new Map();b.exports_outside_api.forEach(m=>{if(!exports.has(m.module))exports.set(m.module,[]);exports.get(m.module).push(m);});
    list(host,'Exports outside interface regions',[...exports],([key,rows])=>details(name(key),rows.length,()=>paged(rows,methodLine)),'No exports outside interface regions.');
    for(const kind of Object.keys(hookNames)) list(host,'Interceptors: '+hookNames[kind],R.hooks.filter(m=>m.hook.kind===kind),m=>`${m.label} · ${site(m)} · target: ${m.hook.target ?? 'unset'}${kind==='around'&&!m.hook.proceeds ? ' · interceptor without ProceedWithCall' : ''}`,'No interceptors of type '+hookNames[kind]+'.');
    list(host,'Stable dependency principle violations',R.sdp_violations,v=>`${name(v.from)} (Instability ${inst(v.from_instability)}) → ${name(v.to)} (Instability ${inst(v.to_instability)})`,'No stable dependency principle violations.');
  }
  const prose=(parts,text)=>(parts??[[false,text]]).map(([code,value])=>code?el('code',{text:value}):value);
  function exportChange(c) {
    const changes={removed:'removed',moved:'moved',signature_changed:'signature changed',body_changed:'body changed',added:'exported method added',export_removed:'no longer exported'};
    const compatibility={compatible:'compatible',incompatible:'incompatible',body_only:'body only',not_applicable:'not applicable'};
    const signature=d=>({param_added:`added ${d.optional?'optional':'required'} parameter ${d.name} (position ${d.index+1})`,param_removed:`removed parameter ${d.name} (position ${d.index+1})`,param_renamed:`renamed parameter ${d.from} to ${d.to} (position ${d.index+1})`,params_reordered:'parameter order changed',default_added:`added default for ${d.name}`,default_removed:`removed default for ${d.name}`,default_changed:`changed default for ${d.name}`,by_value_changed:`changed pass-by-value setting for ${d.name}`,kind_changed:'method kind changed',async_changed:'Async changed'})[d.kind];
    return `${c.label} · ${changes[c.change]} · compatibility: ${compatibility[c.compatibility]}, ${c.public?'public':'non-public'} method, declaration BEFORE: ${c.base_line??'—'}, AFTER: ${c.head_line??'—'}${c.details.length?' · '+c.details.map(signature).join(', '):''} · BEFORE: ${c.callers_base.map(site).join(', ')} · AFTER: ${c.callers_head.map(site).join(', ')}`;
  }
  function finding(f) {
    return el('article',{class:'finding','data-rule':f.rule},el('h3',{text:`${f.title} (${f.rule})`}),f.module&&el('p',{class:'finding-module',text:name(f.module)}),el('p',{},prose(f.message_parts,f.message)),
      f.advice&&el('p',{class:'advice'},'What to do: ',prose(f.advice_parts,f.advice)),
      f.cause&&el('p',{class:'cause',text:`Common cause: module ${name(f.cause.donor)} split. Parts: ${f.cause.parts}.`}),
      f.sites.length ? el('div',{class:'finding-sites'},paged(f.sites.slice(0,10),site),f.sites.length>10 ? details('Remaining sites · '+(f.sites.length-10),f.sites.length-10,()=>paged(f.sites.slice(10),site)) : null) : null);
  }
  function render() {
    if(R.mode!=='query') {subsystems();history();boundaries();}
    reference();
    document.getElementById('app').append(document.getElementById('guide-content').content.cloneNode(true));
  }
  return {render,moduleInfo,methodTip,historyOf,historyScore,finding,exportChange};
}
