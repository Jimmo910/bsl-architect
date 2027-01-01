'use strict';
// Check the CLI exit code for invalid constraints.
const {test,after}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const {spawnSync}=require('node:child_process');
const root=path.resolve(__dirname,'..');
const created=[];
after(()=>{for(const temp of created)assert.equal(fs.existsSync(temp),false,`Temporary directory still exists: ${temp}`);});
const prefix='[[architecture.groups]]\nname="Рабочая"\nmodules=["Первый"]\n';
for(const [name,text,record,reason] of [
 ['empty group','[[architecture.groups]]\nname="Пустая"\n', 'Пустая','group has no modules'],
 ['unmatched pattern alongside a matching one','[[architecture.groups]]\nname="Маски"\nmodules=["Первый","Нет"]\n','Маски','pattern "Нет"'],
 ['unknown subsystem',prefix+'[[architecture.groups]]\nname="Путь"\nsubsystems=["Нет"]\n','Путь','group has no modules'],
 ['unknown group',prefix+'[[architecture.forbidden]]\nname="Запрет"\nfrom="Рабочая"\nto="Нет"\n','Запрет','unknown group'],
 ['duplicate group name',prefix+'[[architecture.groups]]\nname="Рабочая"\nmodules=["Второй"]\n','Рабочая','duplicate name'],
 ['duplicate contract name',prefix+'[[architecture.groups]]\nname="Другая"\nmodules=["Второй"]\n[[architecture.layers]]\nname="Повтор"\norder=["Рабочая","Другая"]\n[[architecture.independent]]\nname="Повтор"\ngroups=["Рабочая","Другая"]\n','Повтор','duplicate contract name'],
 ['unmatched entry point',prefix+'[[architecture.only_through]]\nname="Вход"\ngroup="Рабочая"\nmodules=["Нет"]\n','Вход','pattern "Нет"'],
])test(name,(t)=>{
 const temp=fs.mkdtempSync(path.join(os.tmpdir(),'bsla-components-error-'));
 created.push(temp);
 t.after(()=>fs.rmSync(temp,{recursive:true,force:true}));
 const config=path.join(temp,'rules.toml');fs.writeFileSync(config,text);
 const args=['analyze','--repo',path.join(root,'fixtures/components-oneway/head'),'--out',path.join(temp,'out'),'--config',config,'--no-history','--cache-dir',path.join(temp,'cache')];
 if(process.env.BSLA_TEST_JAVA)args.push('--java',process.env.BSLA_TEST_JAVA);
 const result=spawnSync((process.env.BSLA_COMPONENTS_BIN||path.join(root,'target/debug/bsl-architect')),args,{encoding:'utf8',timeout:900000});
 assert.equal(result.error,undefined);assert.equal(result.status,1,result.stderr);
 assert.ok(result.stderr.includes(record),result.stderr);assert.ok(result.stderr.includes(reason),result.stderr);
 assert.equal(fs.existsSync(path.join(temp,'out/architecture.json')),false);
});
