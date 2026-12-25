import{Au as e,I as t,Ln as n,Mn as r,Nn as i,U as a,ca as o,ha as s,io as c,it as l,la as u,lo as d,rl as f,ro as p,sa as m,so as h,tn as g,uo as ee,va as te,zn as _}from"./chunk-full-app-QmkXln7E.js";import{A as v,At as y,I as b,L as x,M as S,N as C,Nt as w,St as T,T as E,et as D,j as O,m as k,mt as A,rt as j,vt as M,z as N}from"./chunk-framework-C3Q4n2MY.js";import{p as P}from"./chunk-shared-BKiLtBb4.js";import{n as F,t as I}from"./chunk-DangerAction-BtkK2EQt.js";import{t as L}from"./chunk-VChipSet-CI7lLWrj.js";import{t as R}from"./chunk-MarkdownEditor-BNTGQiTF.js";var z={viewBox:`0 0 24 24`,width:`1.2em`,height:`1.2em`};function B(e,t){return D(),C(`svg`,z,[...t[0]||=[v(`path`,{fill:`currentColor`,d:`M10.825 22q-.675 0-1.162-.45t-.588-1.1L8.85 18.8q-.325-.125-.612-.3t-.563-.375l-1.55.65q-.625.275-1.25.05t-.975-.8l-1.175-2.05q-.35-.575-.2-1.225t.675-1.075l1.325-1Q4.5 12.5 4.5 12.337v-.675q0-.162.025-.337l-1.325-1Q2.675 9.9 2.525 9.25t.2-1.225L3.9 5.975q.35-.575.975-.8t1.25.05l1.55.65q.275-.2.575-.375t.6-.3l.225-1.65q.1-.65.588-1.1T10.825 2h2.35q.675 0 1.163.45t.587 1.1l.225 1.65q.325.125.613.3t.562.375l1.55-.65q.625-.275 1.25-.05t.975.8l1.175 2.05q.35.575.2 1.225t-.675 1.075l-1.325 1q.025.175.025.338v.674q0 .163-.05.338l1.325 1q.525.425.675 1.075t-.2 1.225l-1.2 2.05q-.35.575-.975.8t-1.25-.05l-1.5-.65q-.275.2-.575.375t-.6.3l-.225 1.65q-.1.65-.587 1.1t-1.163.45zm1.225-6.5q1.45 0 2.475-1.025T15.55 12t-1.025-2.475T12.05 8.5q-1.475 0-2.488 1.025T8.55 12t1.013 2.475T12.05 15.5`},null,-1)]])}var V=M({name:`material-symbols-settings-rounded`,render:B}),H={class:`ux-item`},U={class:`ux-demo`},W={class:`ux-code`},G=f(N({__name:`UxCodeBlock`,props:{code:{}},setup(e){return(t,n)=>(D(),C(`div`,H,[v(`div`,U,[j(t.$slots,`default`,{},void 0,!0)]),v(`pre`,W,[v(`code`,null,w(e.code),1)])]))}}),[[`__scopeId`,`data-v-209d99ba`]]),K={class:`ux-section`},q={class:`button-group`},J=N({__name:`UxButtons`,setup(e){let t=T(`a`);return(e,n)=>{let r=c,i=p,a=V,o=d,s=_,l=h;return D(),C(`section`,K,[n[10]||=v(`h2`,null,`Buttons`,-1),x(G,{code:`<v-filled-button>Primary</v-filled-button>`},{default:A(()=>[x(r,null,{default:A(()=>[...n[3]||=[b(`Primary`,-1)]]),_:1}),x(r,{disabled:``},{default:A(()=>[...n[4]||=[b(`Disabled`,-1)]]),_:1}),x(r,{loading:!0},{default:A(()=>[...n[5]||=[b(`Loading`,-1)]]),_:1})]),_:1}),x(G,{code:`<v-outlined-button>Secondary</v-outlined-button>`},{default:A(()=>[x(i,null,{default:A(()=>[...n[6]||=[b(`Secondary`,-1)]]),_:1}),x(i,{disabled:``},{default:A(()=>[...n[7]||=[b(`Disabled`,-1)]]),_:1}),x(i,{loading:!0},{default:A(()=>[...n[8]||=[b(`Loading`,-1)]]),_:1})]),_:1}),x(G,{code:`<v-outlined-button class="danger">Danger</v-outlined-button>`},{default:A(()=>[x(i,{class:`danger`},{default:A(()=>[...n[9]||=[b(`Danger`,-1)]]),_:1})]),_:1}),x(G,{code:`<v-icon-button>
  <i-material-symbols:settings-rounded />
</v-icon-button>`},{default:A(()=>[x(o,null,{default:A(()=>[x(a)]),_:1}),x(o,null,{default:A(()=>[x(s)]),_:1}),x(o,null,{default:A(()=>[x(l)]),_:1}),x(o,{loading:!0})]),_:1}),n[11]||=v(`h3`,null,`.button-group`,-1),x(G,{code:`<div class="button-group">
  <button :class="{ selected: active === 'a' }">A</button>
  <button :class="{ selected: active === 'b' }">B</button>
</div>`},{default:A(()=>[v(`div`,q,[v(`button`,{class:y({selected:t.value===`a`}),onClick:n[0]||=e=>t.value=`a`},`Option A`,2),v(`button`,{class:y({selected:t.value===`b`}),onClick:n[1]||=e=>t.value=`b`},`Option B`,2),v(`button`,{class:y({selected:t.value===`c`}),onClick:n[2]||=e=>t.value=`c`},`Option C`,2)])]),_:1})])}}}),Y={class:`ux-section`},X={class:`form-row`,style:{width:`100%`}},Z=`<v-select v-model="val" label="Select" :options="[
  { label: 'Option 1', value: '1' },
  { label: 'Option 2', value: '2' },
]" />`,Q=N({__name:`UxForms`,setup(e){let t=T(``),n=T(``),i=T(``),o=T(``),c=T(``),l=T(!1),u=T(``),d=T(``),f=[{label:`Option 1`,value:`1`},{label:`Option 2`,value:`2`},{label:`Option 3`,value:`3`}];return(e,p)=>{let m=r,h=a,g=s;return D(),C(`section`,Y,[p[13]||=v(`h2`,null,`Form Elements`,-1),x(G,{code:`<v-text-field v-model="text" label="Label" />`},{default:A(()=>[x(m,{modelValue:t.value,"onUpdate:modelValue":p[0]||=e=>t.value=e,label:`Label`},null,8,[`modelValue`])]),_:1}),x(G,{code:`<v-text-field v-model="text" placeholder="Placeholder" />`},{default:A(()=>[x(m,{modelValue:n.value,"onUpdate:modelValue":p[1]||=e=>n.value=e,placeholder:`Enter something...`},null,8,[`modelValue`])]),_:1}),x(G,{code:`<v-text-field v-model="text" error error-text="Required field" />`},{default:A(()=>[x(m,{modelValue:i.value,"onUpdate:modelValue":p[2]||=e=>i.value=e,label:`With Error`,error:``,"error-text":`This field is required`},null,8,[`modelValue`])]),_:1}),x(G,{code:`<v-text-field v-model="text" type="textarea" :rows="3" label="Textarea" />`},{default:A(()=>[x(m,{modelValue:o.value,"onUpdate:modelValue":p[3]||=e=>o.value=e,type:`textarea`,rows:3,label:`Textarea`},null,8,[`modelValue`])]),_:1}),x(G,{code:Z},{default:A(()=>[x(h,{modelValue:c.value,"onUpdate:modelValue":p[4]||=e=>c.value=e,label:`Select`,options:f},null,8,[`modelValue`])]),_:1}),x(G,{code:`<v-checkbox v-model="checked" />`},{default:A(()=>[x(g,{modelValue:l.value,"onUpdate:modelValue":p[5]||=e=>l.value=e},null,8,[`modelValue`]),p[8]||=b(),v(`span`,null,`Checkbox (`+w(l.value?`checked`:`unchecked`)+`)`,1)]),_:1}),x(G,{code:`<v-checkbox indeterminate />`},{default:A(()=>[x(g,{indeterminate:``}),p[9]||=b(),p[10]||=v(`span`,null,`Indeterminate`,-1)]),_:1}),p[14]||=v(`h3`,null,`CSS: .form-row / .form-label`,-1),x(G,{code:`<div class="form-row">
  <div><label class="form-label">Name</label>
    <v-text-field ... /></div>
  <div><label class="form-label">Email</label>
    <v-text-field ... /></div>
</div>`},{default:A(()=>[v(`div`,X,[v(`div`,null,[p[11]||=v(`label`,{class:`form-label`},`Name`,-1),x(m,{modelValue:u.value,"onUpdate:modelValue":p[6]||=e=>u.value=e,placeholder:`Name`},null,8,[`modelValue`])]),v(`div`,null,[p[12]||=v(`label`,{class:`form-label`},`Email`,-1),x(m,{modelValue:d.value,"onUpdate:modelValue":p[7]||=e=>d.value=e,placeholder:`Email`},null,8,[`modelValue`])])])]),_:1})])}}}),ne={class:`ux-section`},re={style:{width:`100%`}},ie=N({__name:`UxFeedback`,setup(e){return(e,t)=>{let n=ee,r=F,i=I;return D(),C(`section`,ne,[t[4]||=v(`h2`,null,`Feedback & Progress`,-1),x(G,{code:`<v-circular-progress indeterminate />
<v-circular-progress indeterminate class="sm" />`},{default:A(()=>[x(n,{indeterminate:``}),x(n,{indeterminate:``,class:`sm`}),t[0]||=v(`span`,{style:{"font-size":`0.8rem`,color:`var(--md-sys-color-on-surface-variant)`}},`default / .sm`,-1)]),_:1}),x(G,{code:`<v-circular-progress indeterminate class="primary" />
<v-circular-progress indeterminate class="error" />`},{default:A(()=>[x(n,{indeterminate:``,class:`primary`}),x(n,{indeterminate:``,class:`secondary`}),x(n,{indeterminate:``,class:`error`})]),_:1}),x(G,{code:`<progress-card :value="65">Uploading <b>file.zip</b></progress-card>`},{default:A(()=>[x(r,{value:65},{default:A(()=>[...t[1]||=[b(`Uploading `,-1),v(`b`,null,`file.zip`,-1)]]),_:1})]),_:1}),t[5]||=v(`h3`,null,`CSS: .progress-track / .progress-fill`,-1),x(G,{code:`<div class="progress-track">
  <div class="progress-fill" :style="{ width: '60%' }" />
</div>`},{default:A(()=>[...t[2]||=[v(`div`,{style:{width:`100%`}},[v(`div`,{class:`progress-track`},[v(`div`,{class:`progress-fill`,style:{width:`60%`}})])],-1)]]),_:1}),t[6]||=v(`h3`,null,`<danger-action>`,-1),x(G,{code:`<danger-action label="Delete account" confirm-text="Are you sure?" @confirm="..." />`},{default:A(()=>[v(`div`,re,[x(i,{label:`Delete account`,"confirm-text":`Are you sure?`,onConfirm:()=>{}})])]),_:1}),t[7]||=v(`h3`,null,`CSS: .alert-danger / .alert-info / .alert-warning`,-1),x(G,{code:`<div class="alert-info show">Info alert message</div>
<div class="alert-danger show">Danger alert</div>
<div class="alert-warning show">Warning alert</div>`},{default:A(()=>[...t[3]||=[v(`div`,{style:{width:`100%`,display:`flex`,"flex-direction":`column`,gap:`8px`}},[v(`div`,{class:`alert-info show`},`Info: Something informational happened.`),v(`div`,{class:`alert-danger show`},[v(`svg`,{xmlns:`http://www.w3.org/2000/svg`,width:`20`,height:`20`,viewBox:`0 0 24 24`,fill:`none`,stroke:`currentColor`,"stroke-width":`2`},[v(`circle`,{cx:`12`,cy:`12`,r:`10`}),v(`line`,{x1:`15`,y1:`9`,x2:`9`,y2:`15`}),v(`line`,{x1:`9`,y1:`9`,x2:`15`,y2:`15`})]),v(`div`,{class:`alert-body`},`Danger: Something went wrong.`)])],-1)]]),_:1})])}}}),ae={class:`ux-section`},oe=`<v-modal v-if="show" @close="show = false">
  <template #headline>Title</template>
  <template #content>Content here</template>
  <template #actions>
    <v-outlined-button @click="show = false">Cancel</v-outlined-button>
    <v-filled-button @click="show = false">OK</v-filled-button>
  </template>
</v-modal>`,se=`<v-dropdown v-model="open">
  <template #trigger>
    <v-outlined-button>Menu</v-outlined-button>
  </template>
  <div class="dropdown-item">Action One</div>
  <div class="dropdown-item selected">Selected</div>
  <div class="dropdown-item danger">Danger</div>
</v-dropdown>`,ce=N({__name:`UxOverlays`,setup(e){let t=T(!1),n=T(!1),r=T(!1);return(e,a)=>{let o=c,s=p,l=i,u=te,f=g,m=d;return D(),C(`section`,ae,[a[19]||=v(`h2`,null,`Overlays`,-1),x(G,{code:oe},{default:A(()=>[x(o,{onClick:a[0]||=e=>t.value=!0},{default:A(()=>[...a[13]||=[b(`Open Modal`,-1)]]),_:1}),t.value?(D(),O(l,{key:0,onClose:a[3]||=e=>t.value=!1},{headline:A(()=>[...a[14]||=[b(`Modal Title`,-1)]]),content:A(()=>[...a[15]||=[v(`p`,null,`This is the modal content area. You can put any content here.`,-1)]]),actions:A(()=>[x(s,{onClick:a[1]||=e=>t.value=!1},{default:A(()=>[...a[16]||=[b(`Cancel`,-1)]]),_:1}),x(o,{onClick:a[2]||=e=>t.value=!1},{default:A(()=>[...a[17]||=[b(`Confirm`,-1)]]),_:1})]),_:1})):S(``,!0)]),_:1}),a[20]||=v(`h3`,null,`<v-dropdown> + .dropdown-item`,-1),x(G,{code:se},{default:A(()=>[x(u,{modelValue:n.value,"onUpdate:modelValue":a[9]||=e=>n.value=e},{trigger:A(()=>[x(s,{onClick:a[4]||=e=>n.value=!n.value},{default:A(()=>[...a[18]||=[b(`Open Dropdown`,-1)]]),_:1})]),default:A(()=>[v(`div`,{class:`dropdown-item`,onClick:a[5]||=e=>n.value=!1},`Action One`),v(`div`,{class:`dropdown-item`,onClick:a[6]||=e=>n.value=!1},`Action Two`),v(`div`,{class:`dropdown-item selected`,onClick:a[7]||=e=>n.value=!1},`Selected Item`),v(`div`,{class:`dropdown-item danger`,onClick:a[8]||=e=>n.value=!1},`Danger Item`)]),_:1},8,[`modelValue`])]),_:1}),x(G,{code:`<!-- Dropdown with icon button trigger -->
<v-dropdown v-model="open">
  <template #trigger>
    <v-icon-button>
      <i-material-symbols:more-horiz />
    </v-icon-button>
  </template>
  <div class="dropdown-item">Edit</div>
  <div class="dropdown-item danger">Delete</div>
</v-dropdown>`},{default:A(()=>[x(u,{modelValue:r.value,"onUpdate:modelValue":a[12]||=e=>r.value=e},{trigger:A(()=>[x(m,null,{default:A(()=>[x(f)]),_:1})]),default:A(()=>[v(`div`,{class:`dropdown-item`,onClick:a[10]||=e=>r.value=!1},`Edit`),v(`div`,{class:`dropdown-item danger`,onClick:a[11]||=e=>r.value=!1},`Delete`)]),_:1},8,[`modelValue`])]),_:1})])}}}),le=[`tabindex`],ue={key:0,class:`v-input-chip__icon`},de={class:`v-input-chip__label`},fe=[`disabled`,`aria-label`],pe=f(N({__name:`VInputChip`,props:{label:{default:``},selected:{type:Boolean,default:!1},disabled:{type:Boolean,default:!1},removeOnly:{type:Boolean,default:!1},ariaLabelRemove:{default:``}},emits:[`remove`,`click`],setup(e,{emit:t}){let n=e,r=t;function i(){!n.disabled&&!n.removeOnly&&r(`click`)}function a(){n.disabled||r(`remove`)}function o(e){(e.key===`Enter`||e.key===` `)&&(e.preventDefault(),i())}return(t,n)=>(D(),C(`div`,{class:y([`v-input-chip`,{"v-input-chip--selected":e.selected,"v-input-chip--disabled":e.disabled,"v-input-chip--remove-only":e.removeOnly}]),tabindex:e.disabled?-1:0,onClick:i,onKeydown:o},[t.$slots.default?(D(),C(`span`,ue,[j(t.$slots,`default`,{},void 0,!0)])):S(``,!0),v(`span`,de,w(e.label),1),v(`button`,{class:`v-input-chip__remove`,type:`button`,disabled:e.disabled,"aria-label":e.ariaLabelRemove||`Remove`,onClick:E(a,[`stop`])},[...n[0]||=[v(`svg`,{viewBox:`0 0 24 24`,width:`18`,height:`18`},[v(`path`,{d:`M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z`})],-1)]],8,fe)],42,le))}}),[[`__scopeId`,`data-v-aa119b53`]]),me={class:`ux-section`},he={class:`top-app-bar`,style:{width:`100%`}},ge={class:`actions`},_e=N({__name:`UxDataDisplay`,setup(e){let t=T(`all`);return(e,r)=>{let i=P,a=L,o=pe,s=n,c=d,u=l,f=g;return D(),C(`section`,me,[r[6]||=v(`h2`,null,`Chips & Data Display`,-1),r[7]||=v(`h3`,null,`<v-filter-chip> + <v-chip-set>`,-1),x(G,{code:`<v-chip-set>
  <v-filter-chip label="All" :selected="filter === 'all'" @click="filter = 'all'" />
  <v-filter-chip label="Active" :selected="filter === 'active'" @click="filter = 'active'" />
</v-chip-set>`},{default:A(()=>[x(a,null,{default:A(()=>[x(i,{label:`All`,selected:t.value===`all`,onClick:r[0]||=e=>t.value=`all`},null,8,[`selected`]),x(i,{label:`Active`,selected:t.value===`active`,onClick:r[1]||=e=>t.value=`active`},null,8,[`selected`]),x(i,{label:`Archived`,selected:t.value===`archived`,onClick:r[2]||=e=>t.value=`archived`},null,8,[`selected`])]),_:1})]),_:1}),r[8]||=v(`h3`,null,`<v-input-chip>`,-1),x(G,{code:`<v-input-chip label="Tag" @remove="..." />`},{default:A(()=>[x(o,{label:`Photo`,onRemove:()=>{}}),x(o,{label:`Video`,selected:``,onRemove:()=>{}}),x(o,{label:`Disabled`,disabled:``})]),_:1}),r[9]||=v(`h3`,null,`CSS: .card / .card.outlined`,-1),x(G,{code:`<div class="card">Default card</div>
<div class="card outlined">Outlined card</div>
<div class="card selected">Selected card</div>`},{default:A(()=>[...r[3]||=[v(`div`,{class:`card`,style:{flex:`1`}},`Default card content`,-1),v(`div`,{class:`card outlined`,style:{flex:`1`}},`Outlined card content`,-1),v(`div`,{class:`card selected`,style:{flex:`1`}},`Selected card content`,-1)]]),_:1}),r[10]||=v(`h3`,null,`CSS: .selectable-card`,-1),x(G,{code:`<div class="selectable-card">Normal</div>
<div class="selectable-card selected">Selected</div>
<div class="selectable-card selecting">Selecting</div>`},{default:A(()=>[...r[4]||=[v(`div`,{class:`selectable-card`,style:{padding:`12px`,flex:`1`}},`Normal`,-1),v(`div`,{class:`selectable-card selected`,style:{padding:`12px`,flex:`1`}},`Selected`,-1),v(`div`,{class:`selectable-card selecting`,style:{padding:`12px`,flex:`1`}},`Selecting`,-1)]]),_:1}),r[11]||=v(`h3`,null,`CSS: .top-app-bar`,-1),x(G,{code:`<div class="top-app-bar">
  <v-icon-button>...</v-icon-button>
  <div class="title">Page Title</div>
  <div class="actions">...</div>
</div>`},{default:A(()=>[v(`div`,he,[x(c,null,{default:A(()=>[x(s)]),_:1}),r[5]||=v(`div`,{class:`title`},`Page Title`,-1),v(`div`,ge,[x(c,null,{default:A(()=>[x(u)]),_:1}),x(c,null,{default:A(()=>[x(f)]),_:1})])])]),_:1})])}}}),ve={class:`ux-section`},ye={style:{display:`flex`,"flex-direction":`column`,gap:`8px`,width:`100%`}},be={style:{display:`flex`,gap:`16px`,"align-items":`flex-start`}},xe={key:0,class:`card`,style:{padding:`8px`}},Se={key:0,class:`card`,style:{padding:`8px`,overflow:`hidden`}},Ce={key:0,class:`card`,style:{padding:`8px`,overflow:`hidden`}},we={class:`nav`,style:{width:`200px`}},Te={class:`active`},Ee={class:`icon`},De={class:`icon`},$={class:`icon`},Oe=N({__name:`UxCssUtilities`,setup(e){let n=T(!0),r=T(3);return(e,i)=>{let a=p,s=u,c=m,l=o,d=t;return D(),C(`section`,ve,[i[12]||=v(`h2`,null,`CSS Utilities`,-1),i[13]||=v(`h3`,null,`.skeleton-text / .skeleton-image`,-1),x(G,{code:`<div class="skeleton-text" style="width: 60%" />
<div class="skeleton-text lg" style="width: 40%" />
<div class="skeleton-image lg" />
<div class="skeleton-checkbox" />`},{default:A(()=>[...i[1]||=[v(`div`,{style:{display:`flex`,gap:`12px`,"align-items":`center`,width:`100%`}},[v(`div`,{class:`skeleton-image lg`}),v(`div`,{style:{flex:`1`,display:`flex`,"flex-direction":`column`,gap:`8px`}},[v(`div`,{class:`skeleton-text`,style:{width:`70%`}}),v(`div`,{class:`skeleton-text lg`,style:{width:`45%`}})]),v(`div`,{class:`skeleton-checkbox`})],-1)]]),_:1}),i[14]||=v(`h3`,null,`.nowrap`,-1),x(G,{code:`<span class="nowrap">Text that won't wrap</span>`},{default:A(()=>[...i[2]||=[v(`span`,{class:`nowrap`},`This text will not wrap to a new line, no matter what.`,-1)]]),_:1}),i[15]||=v(`h3`,null,`Vue Transitions: fade / width / height`,-1),x(G,{code:`<transition name="fade">
  <div v-if="show">Fades in/out</div>
</transition>

<transition name="width">
  <div v-if="show">Width transition</div>
</transition>

<transition name="height">
  <div v-if="show">Height transition</div>
</transition>`},{default:A(()=>[v(`div`,ye,[x(a,{onClick:i[0]||=e=>n.value=!n.value},{default:A(()=>[b(` Toggle (`+w(n.value?`visible`:`hidden`)+`) `,1)]),_:1}),v(`div`,be,[v(`div`,null,[i[3]||=v(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`fade:`,-1),x(k,{name:`fade`},{default:A(()=>[n.value?(D(),C(`div`,xe,`Fade`)):S(``,!0)]),_:1})]),v(`div`,null,[i[4]||=v(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`width:`,-1),x(k,{name:`width`},{default:A(()=>[n.value?(D(),C(`div`,Se,`Width`)):S(``,!0)]),_:1})]),v(`div`,null,[i[5]||=v(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`height:`,-1),x(k,{name:`height`},{default:A(()=>[n.value?(D(),C(`div`,Ce,`Height`)):S(``,!0)]),_:1})])])])]),_:1}),i[16]||=v(`h3`,null,`.surface-card`,-1),x(G,{code:`<div class="surface-card">Surface card with background</div>`},{default:A(()=>[...i[6]||=[v(`div`,{class:`surface-card`,style:{flex:`1`}},`Surface card content with default padding`,-1)]]),_:1}),i[17]||=v(`h3`,null,`.nav (sidebar navigation)`,-1),x(G,{code:`<ul class="nav">
  <li class="active">
    <div class="icon">📁</div>
    <div class="title">Files</div>
    <div class="count">12</div>
  </li>
</ul>`},{default:A(()=>[v(`ul`,we,[v(`li`,Te,[v(`div`,Ee,[x(s)]),i[7]||=v(`div`,{class:`title`},`Files`,-1),i[8]||=v(`div`,{class:`count`},`12`,-1)]),v(`li`,null,[v(`div`,De,[x(c)]),i[9]||=v(`div`,{class:`title`},`Images`,-1),i[10]||=v(`div`,{class:`count`},`48`,-1)]),v(`li`,null,[v(`div`,$,[x(l)]),i[11]||=v(`div`,{class:`title`},`Audio`,-1)])])]),_:1}),i[18]||=v(`h3`,null,`.pagination`,-1),x(G,{code:`<v-pagination :total="100" :limit="10" :page="3" :go="goToPage" />`},{default:A(()=>[x(d,{total:100,limit:10,page:r.value,go:e=>r.value=e},null,8,[`page`,`go`])]),_:1})])}}}),ke={class:`ux-md-editor`},Ae={class:`toolbar`},je={class:`editor-frame`},Me=f(N({__name:`UxMarkdownEditor`,setup(t){let n=T(`# 产品设计评审

本周与团队同步了 **PlainDesk 2.0** 的整体方向，重点是 *编辑器* 的交互模型。参考资料见 [发布计划](https://example.com)，接口约定在 \`useNoteEdit.ts\`。

## 待办事项

- [x] 整理竞品交互对比
- [ ] 绘制 Live Preview 高保真稿
- [ ] ~~手写富文本解析器~~ 改用 syntaxTree

\`\`\`ts
const view = new EditorView({ state, parent })
\`\`\`

缩进代码：

    indented code line
    second line

![架构图](data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='360'%20height='120'%3E%3Crect%20width='360'%20height='120'%20fill='%234f5f9e'/%3E%3Ctext%20x='180'%20y='68'%20font-size='22'%20fill='white'%20text-anchor='middle'%20font-family='sans-serif'%3EPlainDesk%20Architecture%3C/text%3E%3C/svg%3E)

| 指标 | 冷启动 | 滚动 |
| :--- | ---: | :---: |
| 改造前 | 240ms | 12% 掉帧 |
| **工具** | \`vite\` | ~~installed~~ |
| 改造后 | 90ms | 0 掉帧 |

行内公式 $E = mc^2$ 与积分：

$$
\\int_0^\\infty e^{-x} \\, dx = 1
$$

---

---

## Table of Contents

*   [Method 1: PlainApp — no app on the iPhone](#method-1-plainapp-no-app-on-the-iphone)
*   [Method 2: LocalSend — an app on both sides](#method-2-localsend-an-app-on-both-sides)

![Diagram 1](data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='360'%20height='80'%3E%3Crect%20width='360'%20height='80'%20fill='%2300897b'/%3E%3Ctext%20x='180'%20y='48'%20font-size='20'%20fill='white'%20text-anchor='middle'%20font-family='sans-serif'%3EDiagram%201%3C/text%3E%3C/svg%3E)

## Method 1: PlainApp — no app on the iPhone

方法一的内容段落。

> 编辑器是笔记应用的主战场。
`),r=T(document.documentElement.classList.contains(`dark`));function i(){r.value=!r.value,document.documentElement.classList.toggle(`dark`,r.value),e.emit(`color_mode_changed`)}return(e,t)=>(D(),C(`section`,ke,[t[1]||=v(`h2`,null,`MarkdownEditor (Live Preview)`,-1),t[2]||=v(`p`,{class:`hint`},[b(` 光标所在元素显示原始 Markdown 标记，移开后原地渲染；空行输入 `),v(`code`,null,`/`),b(` 呼出块插入菜单。 `)],-1),v(`div`,Ae,[v(`button`,{type:`button`,onClick:i},w(r.value?`☀️ Light`:`🌙 Dark`),1)]),v(`div`,je,[x(R,{modelValue:n.value,"onUpdate:modelValue":t[0]||=e=>n.value=e,placeholder:`Write markdown... (input / for blocks)`},null,8,[`modelValue`])])]))}}),[[`__scopeId`,`data-v-90c516ec`]]),Ne={class:`ux-page`},Pe={class:`ux-main`},Fe=f(N({__name:`UxView`,setup(e){return(e,t)=>(D(),C(`div`,Ne,[t[0]||=v(`header`,{class:`ux-header`},[v(`h1`,null,`UI Component Library`),v(`p`,null,`Base components and reusable CSS patterns. All components are globally registered with V-prefix.`)],-1),v(`main`,Pe,[x(J),x(Q),x(ie),x(ce),x(_e),x(Oe),x(Me)])]))}}),[[`__scopeId`,`data-v-b578e6b5`]]);export{Fe as default};