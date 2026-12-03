import { defineCollection, z } from "astro:content";
import { glob } from "astro/loaders";

const lite = defineCollection({
  loader: glob({ pattern: "**/*.md", base: "./src/content/lite/en" }),
  schema: z.object({
    title: z.string(),
    part: z.string(),
    partIndex: z.number(),
    order: z.number(),
    slug: z.string(),
    description: z.string(),
    minutes: z.number(),
    headings: z.array(
      z.object({
        depth: z.number(),
        text: z.string(),
        id: z.string(),
      }),
    ),
  }),
});

export const collections = { lite };
