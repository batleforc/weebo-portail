// Axios client per the Weebo house rule (weebo-api-contract).
import { defineConfig } from "@hey-api/openapi-ts";

// openapi.json is written by `task recu` (portal dump-spec).
export default defineConfig({
  input: "openapi.json",
  output: "src/client",
  plugins: ["@hey-api/typescript", "@hey-api/sdk", "@hey-api/client-axios"],
});
