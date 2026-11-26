// The engine loads a plugin from a directory, and it looks for an entry
// point at the root of that directory. The implementation lives in `src`,
// so this file is the door the engine knocks on.
//
// The package's `exports` field is not consulted by the engine: a plugin
// directory is loaded by its root entry file and nothing else.
export { default } from "./src/index.ts"
