// Keep case, underscores and slashes distinct. /Me and /me are separate routes,
// and a BASIC alias such as USE_TOOL can sit beside USE TOOL in one table.
export function rowId(term) {
  return "ref-" + term.replaceAll(" ", "-").replace(/[^\w./:()-]/g,
    char => "~" + char.codePointAt(0).toString(16) + "~");
}

// Use the same rendered headings and rows to build the index and the anchors.
// For overloads in one table, link to the first matching registration.
export function lookupTerms(slug, html) {
  const terms = new Map();
  let heading;
  if (slug.startsWith("12-ecosystem-reference/schema/")) {
    heading = /<h3 id="([^"]+)">(\w+)<\/h3>/g;
  } else if (slug.startsWith("06-channels/connectors/")) {
    heading = /<h2 id="([^"]+)">([^<]+) \(<code>([^<]+)<\/code>\)<\/h2>/g;
  }
  if (heading) {
    for (const [, id, name, key] of html.matchAll(heading)) {
      const label = key && key !== name.toLowerCase() ? name + " (" + key + ")" : name;
      terms.set(label.replaceAll("&amp;", "&"), id);
    }
  } else {
    let row;
    const routes = slug.startsWith("08-rest-api-tools/generated/");
    if (routes) {
      row = /<tr>\s*<td>([A-Z]+)<\/td>\s*<td><code>([^<]+)<\/code><\/td>/g;
    } else if (slug.startsWith("04-basic-scripting/generated/") ||
        slug === "10-configuration-deployment/context-config" || slug === "02-architecture-packages/gbot" ||
        slug === "13-ai-os/skills-catalog" || slug === "10-configuration-deployment/environment-variables") {
      row = /<tr>\s*<td><code>([^<]+)<\/code><\/td>/g;
    } else {
      return { html };
    }
    html = html.replace(row, (match, name, path) => {
      const term = routes ? name + " " + path : name;
      if (terms.has(term)) return match;
      const id = rowId(term);
      terms.set(term, id);
      return match.replace("<tr>", '<tr id="' + id + '">');
    });
  }
  return {
    html,
    labels: Array.from(terms.keys()).join("|") || undefined,
    headings: heading && terms.size ? Array.from(terms.values()).join("|") : undefined,
  };
}
