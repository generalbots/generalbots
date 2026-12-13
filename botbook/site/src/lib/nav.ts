import data from "../data/nav.json";
import { books, type BookId } from "./books";

export type NavPage = {
  title: string;
  pageSlug: string;
  href: string;
  description: string;
  minutes: number;
};

export type NavPart = {
  index: number;
  title: string;
  pages: NavPage[];
};

export type BookNav = {
  book: BookId;
  locale: string;
  pageCount: number;
  parts: NavPart[];
};

export type FlatPage = NavPage & {
  book: BookId;
  partIndex: number;
  partTitle: string;
  order: number;
};

const nav = data as { locale: string; books: Record<BookId, BookNav> };

export const bookNav = nav.books;

export const legacyNav: BookNav = (nav.books as Record<string, BookNav>)["legacy"];

export function getBook(id: string): BookNav {
  return bookNav[id as BookId];
}

export function flatPagesFor(book: BookId): FlatPage[] {
  const pages: FlatPage[] = [];
  for (const part of bookNav[book].parts) {
    for (const page of part.pages) {
      pages.push({
        ...page,
        book,
        partIndex: part.index,
        partTitle: part.title,
        order: pages.length + 1,
      });
    }
  }
  return pages;
}

export function pageBySlug(book: BookId, slug: string): FlatPage | undefined {
  return flatPagesFor(book).find((page) => page.pageSlug === slug);
}

export function neighbours(
  book: BookId,
  slug: string,
): { previous?: FlatPage; next?: FlatPage } {
  const pages = flatPagesFor(book);
  const index = pages.findIndex((page) => page.pageSlug === slug);
  if (index === -1) return {};
  return {
    previous: index > 0 ? pages[index - 1] : undefined,
    next: index < pages.length - 1 ? pages[index + 1] : undefined,
  };
}

export function partNumber(partIndex: number): string {
  return String(partIndex).padStart(2, "0");
}

export function shortPart(title: string): string {
  return title.replace(/^Part\s+\d+\s*[—–-]\s*/i, "");
}

export const totalPages = books.reduce(
  (sum, book) => sum + bookNav[book.id].pageCount,
  0,
);
