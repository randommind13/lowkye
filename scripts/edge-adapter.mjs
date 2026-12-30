// Hosting-loader compatibility only. All request/auth/storage logic remains compiled Rust.
import fs from 'node:fs';
const path='dist/server/index_bg.js';let code=fs.readFileSync(path,'utf8');
code=code.replace('import source wasmModule from','import wasmModule from');fs.writeFileSync(path,code);
fs.writeFileSync('dist/server/index.js',"import { fetch as rustFetch } from './index_bg.js';\nexport default { fetch(request, env, ctx) { return rustFetch(request, env, ctx); } };\n");
