import nav from "../data/lite-nav.json";

export type NavPage = {
  title: string;
  slug: string;
  href: string;
  description: string;
};

export type NavPart = {
  index: number;
  title: string;
  pages: NavPage[];
};

export type FlatPage = NavPage & {
  partIndex: number;
  partTitle: string;
  order: number;
};

export const liteNav = nav as {
  book: string;
  locale: string;
  title: string;
  parts: NavPart[];
};

export const flatPages: FlatPage[] = liteNav.parts.flatMap((part) =>
  part.pages.map((page, index) => ({
    ...page,
    partIndex: part.index,
    partTitle: part.title,
    order: index + 1,
  })),
);

// Stamp the global order so prev/next and the chapter counter agree.
flatPages.forEach((page, index) => {
  page.order = index + 1;
});

export const totalPages = flatPages.length;

export function pageBySlug(slug: string): FlatPage | undefined {
  return flatPages.find((page) => page.slug === slug);
}

export function neighbours(slug: string): {
  previous?: FlatPage;
  next?: FlatPage;
} {
  const index = flatPages.findIndex((page) => page.slug === slug);
  if (index === -1) return {};
  return {
    previous: index > 0 ? flatPages[index - 1] : undefined,
    next: index < flatPages.length - 1 ? flatPages[index + 1] : undefined,
  };
}

export function partNumber(partIndex: number): string {
  return String(partIndex).padStart(2, "0");
}

export function shortPart(title: string): string {
  return title.replace(/^Part\s+\d+\s*[—–-]\s*/i, "");
}
