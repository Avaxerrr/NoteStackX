const theme = document.querySelector<HTMLButtonElement>('.theme')!;
theme.addEventListener('click', () => {
  theme.setAttribute('aria-pressed', String(document.documentElement.classList.toggle('dark')));
});

const menu = document.querySelector<HTMLButtonElement>('.menu')!;
const nav = document.querySelector<HTMLElement>('#links')!;
const portable = document.querySelector<HTMLDetailsElement>('.portable')!;
function setMenu(open:boolean) {
  menu.setAttribute('aria-expanded', String(open));
  nav.classList.toggle('open',open);
}
menu.addEventListener('click',()=>{
  const open = !nav.classList.contains('open');
  setMenu(open);
  if (open) nav.querySelector('a')!.focus();
});
document.addEventListener('click',e=>{
  const node = e.target as Node;
  if (!menu.contains(node)) setMenu(false);
  if (!portable.contains(node) || (node as Element).closest('a')) portable.open=false;
});
document.addEventListener('keydown',e=>{
  if(e.key !== 'Escape') return;
  if (nav.classList.contains('open')) {
    setMenu(false);
    menu.focus();
  }
  if(portable.open) {
    portable.open=false;
    portable.querySelector('summary')!.focus();
  }
});

const tabs = [...document.querySelectorAll<HTMLButtonElement>('[role=tab]')];
function choose(active:HTMLButtonElement) {
  tabs.forEach(tab=>{
    const selected = tab === active;
    tab.setAttribute('aria-selected',String(selected));
    tab.tabIndex = selected ? 0 : -1;
    document.getElementById(tab.getAttribute('aria-controls')!)!.hidden = !selected;
  });
}
tabs.forEach((tab,i)=>{
  tab.addEventListener('click',()=>choose(tab));
  tab.addEventListener('keydown',event=>{
    const next = {ArrowRight:i+1, ArrowLeft:i-1, Home:0, End:tabs.length-1}[event.key];
    if(next===undefined) return;
    event.preventDefault();
    const target=tabs[(next+tabs.length)%tabs.length];
    choose(target);
    target.focus();
  });
});

const dialog = document.querySelector('dialog')!;
const full = dialog.querySelector('img')!;
document.querySelectorAll('.zoom').forEach(button=>{
  const shot=button.parentElement!.querySelector('img')!;
  button.addEventListener('click',()=>{
    full.src=shot.src;
    full.alt=shot.alt;
    dialog.showModal();
    dialog.scrollLeft=0;
  });
});
dialog.addEventListener('click',e=>{if(e.target!==full)dialog.close()});

const search=document.querySelector<HTMLInputElement>('.shortcut-search input')!;
const list=document.querySelector<HTMLUListElement>('.commands ul')!;
const status=document.querySelector<HTMLElement>('.commands [role=status]')!;
const entries=[...list.querySelectorAll('li')].map(row=>({
  row, action:row.firstChild!.textContent!.toLowerCase(), keys:[...row.querySelectorAll('kbd')].map(k=>k.textContent!.toLowerCase())
}));
search.addEventListener('input',()=>{
  const terms=search.value.trim().toLowerCase().split(/[+\s]+/);
  let count=0;
  const keyQuery=terms.some(term=>["ctrl","alt","shift"].includes(term));
  for(const {row,action,keys} of entries){
    row.hidden=!terms.every(term=>keys.includes(term) || (!keyQuery && action.includes(term)));
    if(!row.hidden) count++;
  }
  list.scrollTop=0;
  status.textContent=count ? '' : 'No shortcut found. Try “tab” or “Ctrl”.';
});
