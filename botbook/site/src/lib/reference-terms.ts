// Index individual identifiers from the same tables readers see. Avoid
// indexing descriptions, source paths or incidental mentions in examples.
export function lookupTerms(slug: string, body: string): string | undefined {
  let pattern: RegExp;
  if (slug.startsWith("08-rest-api-tools/generated/")) {
    pattern = /^\| ([A-Z]+) \| `([^`]+)` \|/gm;
  } else if (slug.startsWith("12-ecosystem-reference/schema/")) {
    pattern = /^### (\w+)$/gm;
  } else if (slug.startsWith("06-channels/connectors/")) {
    pattern = /^## (.+) \(`([^`]+)`\)$/gm;
  } else if (slug.startsWith("04-basic-scripting/generated/") ||
      slug === "13-ai-os/skills-catalog" || slug === "10-configuration-deployment/environment-variables") {
    pattern = /^\| `([^`]+)` \|/gm;
  } else {
    return;
  }
  const terms = new Set(Array.from(body.matchAll(pattern), match => match.slice(1).join(" ")));
  return terms.size ? Array.from(terms).join("|") : undefined;
}
