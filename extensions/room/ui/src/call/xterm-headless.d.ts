// The package's `module` field names a file it does not ship: its real module is
// imported by its path.
declare module "@xterm/headless/lib-headless/xterm-headless.mjs" {
  export * from "@xterm/headless";
}
