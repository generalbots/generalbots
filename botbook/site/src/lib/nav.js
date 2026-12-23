import data from "../data/nav.json";
import { books } from "./books";

const nav = data;

export const bookNav = nav.books;

export const legacyNav = nav.books["legacy"];

export function getBook(id) {
  return bookNav[id];
}

export function flatPagesFor(book) {
  const pages = [];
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

export function pageBySlug(book, slug) {
  return flatPagesFor(book).find((page) => page.pageSlug === slug);
}

export function neighbours(book, slug) {
  const pages = flatPagesFor(book);
  const index = pages.findIndex((page) => page.pageSlug === slug);
  if (index === -1) return {};
  return {
    previous: index > 0 ? pages[index - 1] : undefined,
    next: index < pages.length - 1 ? pages[index + 1] : undefined,
  };
}

export function partNumber(partIndex) {
  return String(partIndex).padStart(2, "0");
}

export function shortPart(title) {
  return title.replace(/^Part\s+\d+\s*[—–-]\s*/i, "");
}

export const totalPages = books.reduce(
  (sum, book) => sum + bookNav[book.id].pageCount,
  0,
);
