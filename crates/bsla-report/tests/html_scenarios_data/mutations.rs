//! HTML mutations with a scenario identifier, search fragment and replacement.

/// Targeted mutations for the ignored Node.js and jsdom test.
pub const COPY_MUTATIONS: &[(&str, &str, &str)] = &[
    (
        "component parts",
        "paged(m.groups,(g)=>",
        "paged([...m.groups].reverse(),(g)=>",
    ),
    ("component parts", "m.mixed?'yes':'no'", "!m.mixed?'yes':'no'"),
    ("component parts", "m.dump?'yes':'no'", "!m.dump?'yes':'no'"),
    ("component parts", "percent(m.share,1)", "percent(1-m.share,1)"),
    (
        "containers",
        "paged(m.direct_objects,o=>o)",
        "paged(m.direct_objects.slice(1),o=>o)",
    ),
    ("placement hints", "hint.sites", "0"),
    (
        "placement hints",
        "hint.kind==='existing'",
        "hint.kind!=='existing'",
    ),
    ("suggestions", "s.basis==='name_stem'", "s.basis!=='name_stem'"),
    ("suggestions", "s.shared_callers", "s.internal_sites"),
    (
        "CCP:",
        "percent(h.ccp_inside_share,1)",
        "percent(1-h.ccp_inside_share,1)",
    ),
    (
        "CCP:",
        "p.same_component?'yes':'no'",
        "!p.same_component?'yes':'no'",
    ),
    (
        "CCP:",
        "const degree=value=>formatDecimal(value,2);",
        "const degree=value=>formatDecimal(value,1);",
    ),
    ("CCP:", "&&p.both_placed", "&&!p.both_placed"),
    ("method:", "e.line===m.name_line", "e.line!==m.name_line"),
    (
        "method:",
        "['call','by_name'].includes(e.kind)",
        "['call'].includes(e.kind)",
    ),
    (
        "method:",
        "e.from_module===target.module",
        "e.from_module!==target.module",
    ),
    ("complexity:", "was ${m.base_complexity}", "was ${m.complexity}"),
    ("overloaded:", "stats.filter(m=>m.god)", "stats.filter(m=>!m.god)"),
    ("large lists:", "size = 100", "size = 101"),
    ("large lists:", "offset+100", "offset+101"),
    (
        "linked summaries",
        "'Strong subsystem pairs',h.component_pairs,",
        "'Strong subsystem pairs',h.component_pairs.slice(0,10),",
    ),
    (
        "empty data:",
        "No groups qualify for new subsystems.",
        "Data available.",
    ),
    ("empty history:", "No overloaded modules.", ""),
    ("empty history:", "No strong module pairs across components.", ""),
    (
        "empty history:",
        "No strong pairs involving objects without components.",
        "",
    ),
    ("placement details:", "basis[hint.basis]", "basis.mutual"),
    ("placement details:", "sites ${u.sites}", "sites 0"),
    ("comparison chain:", "??side.metrics.chain_next?.[key]", ""),
    ("component parts", "m.dump?'yes':'no'", "m.mixed?'yes':'no'"),
    (
        "reference lists:",
        "H.modules.get(m.module)?.role==='production'",
        "true",
    ),
    ("reference lists:", ".filter(s=>s.sites>0)", ""),
    ("reference lists:", "module?.belonging==='own'&&", ""),
    (
        "depth ranking:",
        "working.filter(m=>!nonRepresentatives.has(m.module))",
        "working.filter(m=>true)",
    ),
    (
        "linked summaries",
        "'Strong subsystem pairs',h.component_pairs,",
        "'Strong subsystem pairs',h.component_pairs.map(()=>h.component_pairs[0]),",
    ),
    (
        "tasks:",
        "h.modules.filter(m=>m.tasks>0)",
        "h.modules.filter(m=>true)",
    ),
    (
        "object containers:",
        "o.containers.join(', ')",
        "o.containers.slice(0,1).join(', ')",
    ),
    ("finding sites:", "f.sites.slice(0,10)", "f.sites.slice(0,100)"),
    (
        "large lists:",
        "module.methods.slice(methodOffset,methodOffset+100)",
        "module.methods.slice(methodOffset)",
    ),
    (
        "label guard: used",
        "c.methods_used.join(\", \")",
        "c.methods_used.map(m=>m.split('.').pop()).join(\", \")",
    ),
    (
        "history: word forms",
        "${m.activity}",
        "${m.commits} changes, ${m.tasks} tasks",
    ),
    ("card numbers:", "${d.value}", "${d.value.replace('.',',')}"),
    (
        "comparison chain: only",
        "const R = unpackPage(JSON.parse(document.getElementById(\"report\").textContent));",
        "const R = unpackPage(JSON.parse(document.getElementById(\"report\").textContent)); for(const side of [R.head_metrics,R.base_metrics].filter(Boolean)) for(const c of side.cycles) c.edges=[];",
    ),
];

/// Mutations requiring only Node.js and jsdom.
pub const ADDITIONAL_MUTATIONS: &[(&str, &str, &str)] = &[
    ("empty history:", "No overloaded modules.", ""),
    ("empty history:", "No strong module pairs across components.", ""),
    (
        "empty history:",
        "No strong pairs involving objects without components.",
        "",
    ),
    ("component parts:", "Number(b.mixed)-Number(a.mixed)", "0"),
    (
        "component parts:",
        "Mixed subsystem: ${m.mixed",
        "Unrelated large parts: ${m.mixed",
    ),
    (
        "shotgun surgery: own",
        "module.role==='production'&&module.belonging==='own'",
        "module.belonging==='own'",
    ),
    (
        "shotgun surgery: own",
        "module.role==='production'&&module.belonging==='own'",
        "module.role==='production'",
    ),
    (
        "shotgun surgery: own",
        "b.callers-a.callers",
        "a.callers-b.callers",
    ),
    (
        "shotgun surgery: own",
        "(b.share??-1)-(a.share??-1)",
        "(a.share??-1)-(b.share??-1)",
    ),
    (
        "shotgun surgery: own",
        "keyOrder(a.method.label,b.method.label)",
        "keyOrder(b.method.label,a.method.label)",
    ),
    (
        "shotgun surgery: own",
        "a.method.name_line-b.method.name_line",
        "b.method.name_line-a.method.name_line",
    ),
    (
        "missing value guard:",
        "basis[hint.basis] ?? 'unspecified'",
        "basis[hint.basis]",
    ),
    (
        "missing value guard:",
        "hint.target ?? 'unspecified'",
        "hint.target",
    ),
    (
        "missing value guard:",
        "v.from_group ?? 'unspecified source group'",
        "v.from_group",
    ),
    (
        "missing value guard:",
        "v.to_group ?? 'unspecified target group'",
        "v.to_group",
    ),
    (
        "missing value guard:",
        "v.to_group ?? '(unspecified)'",
        "v.to_group",
    ),
    (
        "missing value guard:",
        "R.labels.components[k] ?? 'No subsystem specified'",
        "R.labels.components[k]",
    ),
    (
        "missing value guard:",
        "v.from_group!=null&&v.to_group!=null",
        "v.from_group!=null||v.to_group!=null",
    ),
    (
        "containers:",
        ". High module share: ${m.dump",
        ". High share: ${m.dump",
    ),
    (
        "linked summaries",
        "'Strong subsystem pairs',h.component_pairs,",
        "'Strong subsystem pairs',h.component_pairs.slice(0,10),",
    ),
    // Check hint bases, part users, rounding, method cards and no-subsystem findings.
    (
        "part users and hint basis",
        "mutual:'by mutual calls'",
        "mutual:'by reciprocity'",
    ),
    (
        "part users and hint basis",
        "m.group_users?.[i]",
        "m.group_users?.[0]",
    ),
    (
        "part users and hint basis",
        "m.separate_users ?",
        "!m.separate_users ?",
    ),
    ("linked summaries", "m.separate_users ?", "false ?"),
    (
        "rounding:",
        "Math.round(Math.abs(value)*scale)",
        "Math.floor(Math.abs(value)*scale)",
    ),
    ("rounding:", "BigInt(total)/2n", "0n"),
    (
        "rounding:",
        "formatDecimal(share*100,1)",
        "formatDecimal(share*100,2)",
    ),
    (
        "missing value guard:",
        "target: ${m.hook.target ?? 'unset'}",
        "target: ${m.hook.target}",
    ),
    ("no-subsystem finding", "text:name(f.module)", "text:f.module"),
];
