import { z } from "zod";

// Build/runtime configuration is validated here so the rest of the app never
// reads `import.meta.env` (or `process.env`) directly.
const envSchema = z.object({
  MODE: z.string(),
  DEV: z.boolean(),
});

export const env = envSchema.parse({
  MODE: import.meta.env.MODE,
  DEV: import.meta.env.DEV,
});
