// Check fixture data without running the analyzer or CLI.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { test } = require('node:test');
const root = __dirname;
const read = (name, file) => fs.readFileSync(path.join(root, name, file), 'utf8');
const expected = (name, file = 'expected.json') => JSON.parse(read(name, file));
const key = name => `Рабочий:CommonModule.${name}`;
const common = name => `Рабочий/src/CommonModules/${name}/Module.bsl`;
function walk(dir) {
    return fs.readdirSync(dir, { withFileTypes: true }).flatMap(entry => {
        const file = path.join(dir, entry.name);
        return entry.isDirectory() ? walk(file) : [file];
    });
}

test('procedure names cannot be the BSL execute keyword', () => {
    const bad = walk(root).filter(file => file.endsWith('.bsl') &&
        /^(?:Процедура|Функция)\s+Выполнить\s*\(/mu.test(fs.readFileSync(file, 'utf8')));
    assert.deepEqual(bad, []);
    const text = read('dynamic-calls', `head/${common('Вызовы')}`);
    assert.match(text, /    Выполнить\("Сообщить\(1\)"\);/u);
    assert.match(text, /Запрос\.Выполнить\(\);/u);
    assert.equal(expected('common-module-call').edges[0].to_method, 'Обработать');
});

test('split topics use names and moves use keys', () => {
    const data = expected('diff-split-module');
    assert.deepEqual(data.base_metrics[key('Донор')].topics, [
        { name: 'Арифметика', source: 'split', methods: ['Разность', 'Сумма'] },
        { name: 'Коллекции', source: 'split', methods: ['Первый', 'Последний'] },
        { name: 'Текст', source: 'split', methods: ['ДлинаКода', 'СтрокаКода'] },
    ]);
    assert.deepEqual(data.diff.modules_split[0].into,
        ['Арифметика', 'Коллекции', 'Текст'].map(key));
});

test('both modes retain the form-only call to a removed module without an external edge', () => {
    const name = 'diff-removed-module';
    const file = 'Рабочий/src/DataProcessors/Экран/Forms/Форма/Module.bsl';
    for (const [json, code] of [['expected.json', 74], ['expected-block.json', 1]]) {
        const data = expected(name, json);
        assert.deepEqual(data.diff.removed_calls.filter(call => call.module === 'ТолькоФорма'), [{
            kind: 'module', module: 'ТолькоФорма', method: 'МетодФормы', file, line: 5,
            from_module: 'Рабочий:DataProcessor.Экран/Form.Форма', from_method: 'Запуск',
            target: key('ТолькоФорма'),
        }]);
        assert.deepEqual(data.external_edges.map(edge => edge.module), ['Старый', 'Старый', 'ТолькоФорма']);
        assert.equal(data.exit_code, code);
        assert.deepEqual(data.base_metrics[key('ТолькоФорма')],
            { ce: 0, ca_files: 1, ca_sites: 1, lcom4: 1 });
    }
    for (const revision of ['base', 'head']) {
        assert.equal(read(name, `${revision}/${file}`).split('\n')[4], '    ТолькоФорма.МетодФормы();');
        const others = walk(path.join(root, name, revision)).filter(p => p.endsWith('.bsl') && !p.endsWith(file));
        assert.deepEqual(others.filter(p => /ТолькоФорма\s*\./u.test(fs.readFileSync(p, 'utf8'))), []);
    }
    assert.match(read(name, `base/${common('ТолькоФорма')}`), /Процедура МетодФормы\(\) Экспорт/u);
    assert.equal(fs.existsSync(path.join(root, name, 'head', common('ТолькоФорма'))), false);
});

test('an unfinished method remains a second LCOM4 component', () => {
    assert.deepEqual(expected('unparsed-file').metrics[key('Сломанный')],
        { ce: 1, ca_files: 0, ca_sites: 0, lcom4: 2, methods: 2 });
    assert.equal(read('unparsed-file', `head/${common('Сломанный')}`).split('\n')[4], 'Процедура Ошибка()');
});

test('Ce growth warns even below the threshold', () => {
    const name = 'diff-rename-and-regression';
    const data = expected(name);
    assert.equal(data.base_metrics[key('Рост')].ce, 1);
    assert.equal(data.metrics[key('Рост')].ce, 2);
    assert.match(read(name, 'head/bsl-architect.toml'), /ce = 2/u);
    assert.deepEqual(data.findings, [{ rule: 'ce', level: 'warn', module: key('Рост') }]);
    assert.equal(data.exit_code, 74);
    assert.equal(data.base_metrics[key('Стабильный')].ce, 3);
    assert.equal(data.metrics[key('Стабильный')].ce, 3);
    assert.deepEqual(read(name, `base/${common('Рост')}`).trim().split('\n'),
        ['Процедура Запуск()', '    СтароеИмя.Обработать();', 'КонецПроцедуры']);
    assert.deepEqual(read(name, `head/${common('Рост')}`).trim().split('\n'),
        ['Процедура Запуск()', '    НовоеИмя.Обработать();', '    ЦельБ.Обработать();', 'КонецПроцедуры']);
    assert.deepEqual(data.diff.sites_added, [data.edges.find(edge => edge.from === key('Рост') && edge.to === key('ЦельБ'))]);
});

test('tests_only has a separate finding triple', () => {
    const data = expected('unused-exports');
    const states = data.unused_exports.filter(item => ['НетВызовов', 'ТолькоТесты'].includes(item.method));
    assert.equal(states.length, 2);
    assert.equal(new Set(states.map(item => item.module)).size, 2);
    assert.deepEqual(states.map(item => item.state).sort(), ['no_calls', 'tests_only']);
    assert.deepEqual(data.findings, ['Заимствованный', 'Сервис', 'ТестовыйСервис'].map(name =>
        ({ rule: 'unused-export', level: 'info', module: key(name) })));
    assert.equal(data.exit_code, 0);
    assert.equal(read('unused-exports', 'head/yaxunit/src/CommonModules/Проверки/Module.bsl').split('\n')[1],
        '    ТестовыйСервис.ТолькоТесты();');
    assert.match(read('unused-exports', `head/${common('ТестовыйСервис')}`), /Процедура ТолькоТесты\(\) Экспорт/u);
});

test('the negative case checks the built-in any_literal = false default', () => {
    const name = 'by-name';
    assert.doesNotMatch(read(name, 'head/bsl-architect.toml'), /any_literal/u);
    const data = expected(name);
    assert.deepEqual(data.edges.filter(edge => edge.form === 'name_literal').map(edge => edge.line), [11]);
    assert.deepEqual(data.edges.filter(edge => edge.file === common('Вызовы') && edge.line === 3), []);
    assert.equal(read(name, `head/${common('Вызовы')}`).split('\n')[2], '    Сообщить("Сервис.Фоновая");');
});

test('English Documents, Catalogs and DataProcessors produce three manager edges', () => {
    const name = 'english-dialect';
    const data = expected(name);
    assert.deepEqual(data.edges.filter(edge => edge.form === 'manager').map(edge => [edge.to, edge.to_method, edge.line]), [
        ['Рабочий:Document.Order/ManagerModule', 'Check', 3],
        ['Рабочий:Catalog.Item/ManagerModule', 'Check', 11],
        ['Рабочий:DataProcessor.Tool/ManagerModule', 'Check', 12],
    ]);
    assert.equal(data.metrics[key('Caller')].ce, 5);
    assert.equal(data.metrics[key('Caller')].ce_sites, 5);
    assert.deepEqual(data.external_edges, []);
    assert.deepEqual(read(name, `head/${common('Caller')}`).split('\n').slice(10, 12),
        ['    Catalogs.Item.Check();', '    DataProcessors.Tool.Check();']);
    assert.match(read(name, `head/${common('Caller')}`), /Catalogs\.Item\.FindByCode\("1"\);/u);
    for (const [collection, object] of [['Catalogs', 'Item'], ['DataProcessors', 'Tool']]) {
        assert.equal(read(name, `head/Рабочий/src/${collection}/${object}/ManagerModule.bsl`),
            'Procedure Check() Export\n    Message(1);\nEndProcedure\n');
    }
});

test('deviations use table cells independent of Markdown formatting', () => {
    const data = expected('size-and-ce');
    assert.deepEqual(data.mr_comment_deviation_rows, [
        ['thresholds.ce', '6', '2'], ['thresholds.module_lines', '1000', '30'],
    ]);
    assert.deepEqual(data.mr_comment_contains, ['Non-default settings']);
    assert.deepEqual(data.mr_comment_deviation_rows,
        data.deviations.map(item => [item.key, item.default, item.value]));
});
