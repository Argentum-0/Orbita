from pathlib import Path
import shutil, zipfile, hashlib, subprocess, json, os
root=Path(__file__).resolve().parents[1]
dist=Path(os.environ.get('ORBITA_DIST',root/'dist'))
dist.mkdir(exist_ok=True)
os.chdir(root)
binary=Path(os.environ.get('CARGO_TARGET_DIR',root/'target'))/'x86_64-pc-windows-msvc/release/orbita.exe'
shutil.copyfile(binary,dist/'Orbita.exe')
target="x86_64-pc-windows-msvc"
def cargo(*args):
    return subprocess.check_output(['cargo', *args, '--locked', '--offline'],encoding='utf-8')
metadata=json.loads(cargo('metadata','--format-version=1','--filter-platform',target))
packages={(p['name'],p['version']):Path(p['manifest_path']).parent for p in metadata['packages']}
deps=sorted(set(cargo('tree','--target',target,'--edges','normal','--no-dedupe','--prefix','none','--format','{p} {l}').splitlines()))
sections={}
inventory=[]
for line in deps:
    name,v,license=line.split(' ',2)
    if name=='orbita': continue
    license=license.removeprefix('(proc-macro) ')
    inventory.append(f'{name} {v} — {license}   https://crates.io/crates/{name}/{v[1:]}')
    pkg=packages[name,v[1:]]
    for f in sorted(pkg.iterdir()):
        if f.is_file() and f.name.lower().startswith(('license','licence','notice','copyright','copying','unlicense','third-party','third_party')):
            text=f.read_text('utf-8-sig',errors='replace').strip()
            sections.setdefault(text,[]).append(f'{name} {v} / {f.name}')
version=next(p['version'] for p in metadata['packages'] if p['id']==metadata['resolve']['root'])
notices=f'Orbita {version} — сторонние библиотеки\n\n'+'\n'.join(inventory)+'\n\n'
for txt, packages in sections.items():
    notices+='='*68+'\n'+'\n'.join(packages)+'\n\n'+txt+'\n\n'
(dist/'Лицензии библиотек.txt').write_text(notices,encoding='utf-8-sig')
archive=dist/f'Orbita-{version}-Windows-x64.zip'
items=['Orbita.exe','Лицензии библиотек.txt']
with zipfile.ZipFile(archive,'w',zipfile.ZIP_DEFLATED,compresslevel=8) as z:
    for name in items: z.write(dist/name,name)
with zipfile.ZipFile(archive) as z:
    assert z.testzip() is None and z.namelist()==items and z.read('Orbita.exe')==binary.read_bytes()
    print('SHA256 exe',hashlib.sha256(z.read('Orbita.exe')).hexdigest())
    print('zip',archive.stat().st_size,'exe',binary.stat().st_size,'packages',len(inventory))
