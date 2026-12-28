"""Windows x64 product notices. Python 3.11+, extrude-licenses 2.2.0."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tomllib
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ROOT / 'xtask/notice-sources'


def supplements():
    index = json.loads((SOURCES / 'index.json').read_bytes())
    result = {}
    for source, group in index.items():
        texts = []
        for filename, ref in group['files'].items():
            data = (SOURCES / ref['file']).read_bytes()
            if hashlib.sha256(data).hexdigest() != ref['sha256']:
                raise ValueError(f'Changed license text: {source}{filename}')
            texts.append(source + filename + '\n\n' + data.decode('utf-8-sig').strip())
        for key, pkg in group['packages'].items():
            if key in result:
                raise ValueError(f'Duplicate license source: {key}')
            result[key] = (pkg, '\n\n'.join(texts))
    return result


def collect(tool, audit=None, appendix=None):
    if subprocess.check_output([tool, '--version']).strip() != b'extrude-licenses 2.2.0':
        raise ValueError('Install extrude-licenses =2.2.0 with --locked')
    web = ROOT / 'apps/desktop'

    def scan(*projects):
        args = [arg for p in projects for arg in ('-p', p)]
        return json.loads(subprocess.check_output(
            [tool, '--target', 'x86_64-pc-windows-msvc', '--frozen', *args, '-P', 'json']))

    packages = scan(web / 'src-tauri', ROOT / 'crates/unvet-cli')
    lock = json.loads((web / 'package-lock.json').read_bytes())['packages']
    expected = {(key.split('node_modules/')[-1], item['version']): item.get('integrity')
                for key, item in lock.items() if key and not item.get('dev')
                and 'win32' in item.get('os', ['win32']) and 'x64' in item.get('cpu', ['x64'])}
    node = {(p['name'], p['version']): p for p in scan(web / 'package.json')}
    if missing := expected.keys() - node.keys():
        raise ValueError(f'Run npm ci before packaging: missing {sorted(missing)}')
    rust_count = len(packages)
    packages += [node[k] for k in sorted(expected)]
    extra = {}
    if audit is None:
        extra = supplements()
        cargo = tomllib.loads((ROOT / 'Cargo.lock').read_text(encoding='utf8'))['package']
        identities = {}
        for p in cargo:
            key = p['name'], p['version']
            identities.setdefault(key, set()).add(p.get('checksum', p.get('source')))

    for i, p in enumerate(packages):
        p.pop('license_file', None)
        name, version = p['name'], p['version']
        key = f'{name}@{version}'
        if not p['license']:
            raise ValueError(f'Missing license for {key}')
        if p['license_text'].strip():
            continue
        if name == 'unuit-d2d' and p['license'] == 'MIT':
            p['license_text'] = (ROOT / 'vendor/unuit/LICENSE').read_text(encoding='utf8').strip()
        elif key in extra:
            spec, text = extra[key]
            ids = identities.get((name, version)) if i < rust_count else {expected[name, version]}
            if ids != {spec['integrity']} or spec['license'] != p['license'].strip():
                raise ValueError(f'License or locked source changed: {key}')
            p['license_text'] = text
    if audit is not None:
        release = ROOT / os.environ.get('CARGO_TARGET_DIR', 'target') / 'release'
        artifacts = [arg for path in sorted(release.iterdir())
                     if path.suffix.lower() in ('.exe', '.dll') and path.name != 'xtask.exe'
                     for arg in ('--review-artifact', path)]
        return json.loads(subprocess.check_output([
            tool, '-i', '-', '--supplements', SOURCES / 'index.json',
            '--cargo-lock', ROOT / 'Cargo.lock', '--npm-lock', web / 'package-lock.json',
            '--review', SOURCES / 'review.json', '--review-scope', 'UNVET Windows x86_64 binary',
            *artifacts, '--fail-on-unreviewed', '--review-notices', appendix, '--audit-json', audit, '-P', 'json'], input=json.dumps(packages).encode()))
    return packages


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('tool')
    parser.add_argument('output', type=Path)
    parser.add_argument('--records', action='store_true', help='JSON input for combined UNPM packaging')
    parser.add_argument('--audit-json', type=Path, help='Run the 2.2.0 review and create an audit')
    parser.add_argument('--reference-file', type=Path, help='Export the reviewed selection appendix for the combined notice')
    args = parser.parse_args()
    if args.reference_file and not (args.records and args.audit_json):
        parser.error('--reference-file requires --records and --audit-json')
    if args.audit_json and args.records and not args.reference_file:
        parser.error('Review records require --reference-file for the distribution appendix')
    with tempfile.TemporaryDirectory() as tmp:
        notice = Path(tmp) / 'review.md'
        data = collect(args.tool, args.audit_json, notice)
        appendix = notice.read_bytes() if args.audit_json else b''
    if args.audit_json:
        audit = json.loads(args.audit_json.read_bytes())
        decisions = audit['review']
        approved = sum(p['decision'] == 'approved' for p in decisions['packages'])
        excluded = sum(p['decision'] == 'not_distributed' for p in decisions['packages'])
        print(f"UNVET review: {approved} approved, {excluded} not distributed, "
              f"{len(decisions['unresolved'])} unresolved: {', '.join(decisions['unresolved'])}")
    if args.reference_file:
        with args.reference_file.open('xb') as out:
            out.write(appendix)
    body = json.dumps(data).encode()
    if not args.records:
        missing = sorted(f"{r['name']}@{r['version']}" for r in data if not r['license_text'])
        print(f'{len(data)} packages, {len(missing)} without full text:', ', '.join(missing))
        body = subprocess.check_output([args.tool, '-i', '-', '-P', 'notices-md'], input=body) + appendix
    if not args.records and any(prefix in body.lower().replace(b'\\', b'/')
                                for prefix in (b':/users/', b'/home/', b'file:///')):
        raise ValueError('Check local paths in notices')
    with args.output.open('xb') as out:
        out.write(body)


if __name__ == '__main__':
    main()
