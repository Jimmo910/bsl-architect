// Decode page tables. Only architecture.json holds the full report.
function unpackPage(packed) {
  const strings=[];
  let previous="";
  for(const [id,prefix,suffix] of packed.strings) {
    previous=previous.slice(0,prefix)+suffix;
    strings[id]=previous;
  }
  function decode(value) {
    if (typeof value === "number" && value < 0) return strings[-value-1];
    if (!Array.isArray(value)) return value;
    const [code,...row] = value;
    if (code === -2) return row[0];
    if (code === -3) return decode(packed.records[row[0]]);
    if (code === -1) return row.map(decode);
    return Object.fromEntries(packed.layouts[code].map((key,i) => [key,decode(row[i])]));
  }
  function edge(row) {
    const [from_module,from_method,from_object,external,module,method,file,line,kind,source] = row;
    return {from_module:from_module || null,from_method:from_method || null,from_object:from_object || null,
      to:{[external ? "external" : "internal"]:{module,method}},file,line,kind,source};
  }
  const page = decode(packed.data);
  for (const side of [page.base,page.head].filter(Boolean)) {
    for(const module of side.modules) for(const method of module.methods??[]) method.label=method.label.join("");
    side.edges = side.edges.map(edge);
    side.provenance.external = side.provenance.external.map(edge);
  }
  if (page.query) {
    page.query.sites = page.query.sites.map(edge);
    page.head.edges = page.query.sites;
  }
  if (page.diff) {
    page.diff.sites_added = page.diff.sites_added.map(edge);
    page.diff.sites_removed = page.diff.sites_removed.map(edge);
    const base = new Map(page.base_metrics?.modules.map(m => [m.module,m]));
    const head = new Map(page.head_metrics.modules.map(m => [m.module,m]));
    page.diff.metric_deltas.forEach(d => {d.base=base.get(d.base_module) ?? null;d.head=head.get(d.head_module) ?? null;});
  }
  return page;
}

// Match the formatting steps in bsla_core::boundaries.
// Scale by 10^p, round ties away from zero, rescale and format.
function formatDecimal(value, precision) {
  const scale=10**precision, rounded=Math.sign(value)*Math.round(Math.abs(value)*scale)/scale;
  return (Object.is(rounded,-0) ? '-'+(0).toFixed(precision) : rounded.toFixed(precision));
}
// Multiply shares by 100 and keep one decimal place.
function formatShare(share) {
  return formatDecimal(share*100,1)+'%';
}
// Use integer arithmetic for percentages from counts.
// A zero denominator gives an em dash without a percent sign.
function formatRatio(part, total) {
  if(!total) return '—';
  const tenths=(BigInt(part)*1000n+BigInt(total)/2n)/BigInt(total);
  return `${tenths/10n}.${tenths%10n}%`;
}
// Use two decimal places for Instability as in the MR comment.
function formatInstability(value) {
  return value==null ? '—' : formatDecimal(value,2);
}
