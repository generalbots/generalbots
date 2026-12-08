import { defineCollection, z } from "astro:content";
import { glob } from "astro/loaders";

const docs = defineCollection({
  loader: glob({ pattern: "**/*.md", base: "./src/content" }),
  schema: z.object({
    book: z.enum(["lite", "standard", "ops", "dev", "legacy"]),
    title: z.string(),
    part: z.string(),
    partIndex: z.number(),
    order: z.number(),
    pageSlug: z.string(),
    description: z.string(),
    minutes: z.number(),
    headings: z.array(
      z.object({
        depth: z.number(),
        text: z.string(),
        id: z.string(),
      }),
    ),
    // Set on a legacy chapter that a BotBook edition now owns (#3275): the old
    // address keeps working and points at the page that owns the material.
    movedTo: z.string().optional(),
    movedToTitle: z.string().optional(),
    movedToBook: z.enum(["lite", "standard", "ops", "dev"]).optional(),
  }),
});

export const collections = { docs };
