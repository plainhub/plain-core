import{Ba as e,C as t,Fa as n,Hi as r,Ji as i,Pa as a,Qn as o,Ra as s,U as c,Ui as l,Va as u,Vi as d,Xi as f,Xt as p,Yn as m,an as h,hc as g,j as _,kl as ee,rn as te}from"./chunk-full-app-Dd8rDIB-.js";import{$ as v,A as y,At as b,Dt as x,F as S,I as C,M as w,R as T,ft as E,ht as D,j as O,k,nt as A,p as j,w as M,yt as N}from"./chunk-framework-Cou9Porl.js";import{t as P}from"./chunk-VChipSet-CU5ljIRa.js";import{t as F}from"./chunk-VFilterChip-C0371ooy.js";import{n as I,t as L}from"./chunk-DangerAction-CXlQgVzY.js";import{t as R}from"./chunk-MarkdownEditor-BShs2cx6.js";var z={viewBox:`0 0 24 24`,width:`1.2em`,height:`1.2em`};function B(e,t){return v(),w(`svg`,z,[...t[0]||=[k(`path`,{fill:`currentColor`,d:`M10.825 22q-.675 0-1.162-.45t-.588-1.1L8.85 18.8q-.325-.125-.612-.3t-.563-.375l-1.55.65q-.625.275-1.25.05t-.975-.8l-1.175-2.05q-.35-.575-.2-1.225t.675-1.075l1.325-1Q4.5 12.5 4.5 12.337v-.675q0-.162.025-.337l-1.325-1Q2.675 9.9 2.525 9.25t.2-1.225L3.9 5.975q.35-.575.975-.8t1.25.05l1.55.65q.275-.2.575-.375t.6-.3l.225-1.65q.1-.65.588-1.1T10.825 2h2.35q.675 0 1.163.45t.587 1.1l.225 1.65q.325.125.613.3t.562.375l1.55-.65q.625-.275 1.25-.05t.975.8l1.175 2.05q.35.575.2 1.225t-.675 1.075l-1.325 1q.025.175.025.338v.674q0 .163-.05.338l1.325 1q.525.425.675 1.075t-.2 1.225l-1.2 2.05q-.35.575-.975.8t-1.25-.05l-1.5-.65q-.275.2-.575.375t-.6.3l-.225 1.65q-.1.65-.587 1.1t-1.163.45zm1.225-6.5q1.45 0 2.475-1.025T15.55 12t-1.025-2.475T12.05 8.5q-1.475 0-2.488 1.025T8.55 12t1.013 2.475T12.05 15.5`},null,-1)]])}var V=D({name:`material-symbols-settings-rounded`,render:B}),H={class:`ux-item`},U={class:`ux-demo`},W={class:`ux-code`},G=g(T({__name:`UxCodeBlock`,props:{code:{}},setup(e){return(t,n)=>(v(),w(`div`,H,[k(`div`,U,[A(t.$slots,`default`,{},void 0,!0)]),k(`pre`,W,[k(`code`,null,b(e.code),1)])]))}}),[[`__scopeId`,`data-v-209d99ba`]]),K={class:`ux-section`},q={class:`button-group`},J=T({__name:`UxButtons`,setup(t){let r=N(`a`);return(t,i)=>{let o=n,c=a,l=V,u=e,d=p,f=s;return v(),w(`section`,K,[i[10]||=k(`h2`,null,`Buttons`,-1),C(G,{code:`<v-filled-button>Primary</v-filled-button>`},{default:E(()=>[C(o,null,{default:E(()=>[...i[3]||=[S(`Primary`,-1)]]),_:1}),C(o,{disabled:``},{default:E(()=>[...i[4]||=[S(`Disabled`,-1)]]),_:1}),C(o,{loading:!0},{default:E(()=>[...i[5]||=[S(`Loading`,-1)]]),_:1})]),_:1}),C(G,{code:`<v-outlined-button>Secondary</v-outlined-button>`},{default:E(()=>[C(c,null,{default:E(()=>[...i[6]||=[S(`Secondary`,-1)]]),_:1}),C(c,{disabled:``},{default:E(()=>[...i[7]||=[S(`Disabled`,-1)]]),_:1}),C(c,{loading:!0},{default:E(()=>[...i[8]||=[S(`Loading`,-1)]]),_:1})]),_:1}),C(G,{code:`<v-outlined-button class="danger">Danger</v-outlined-button>`},{default:E(()=>[C(c,{class:`danger`},{default:E(()=>[...i[9]||=[S(`Danger`,-1)]]),_:1})]),_:1}),C(G,{code:`<v-icon-button>
  <i-material-symbols:settings-rounded />
</v-icon-button>`},{default:E(()=>[C(u,null,{default:E(()=>[C(l)]),_:1}),C(u,null,{default:E(()=>[C(d)]),_:1}),C(u,null,{default:E(()=>[C(f)]),_:1}),C(u,{loading:!0})]),_:1}),i[11]||=k(`h3`,null,`.button-group`,-1),C(G,{code:`<div class="button-group">
  <button :class="{ selected: active === 'a' }">A</button>
  <button :class="{ selected: active === 'b' }">B</button>
</div>`},{default:E(()=>[k(`div`,q,[k(`button`,{class:x({selected:r.value===`a`}),onClick:i[0]||=e=>r.value=`a`},`Option A`,2),k(`button`,{class:x({selected:r.value===`b`}),onClick:i[1]||=e=>r.value=`b`},`Option B`,2),k(`button`,{class:x({selected:r.value===`c`}),onClick:i[2]||=e=>r.value=`c`},`Option C`,2)])]),_:1})])}}}),Y={class:`ux-section`},X={class:`form-row`,style:{width:`100%`}},Z=`<v-select v-model="val" label="Select" :options="[
  { label: 'Option 1', value: '1' },
  { label: 'Option 2', value: '2' },
]" />`,Q=T({__name:`UxForms`,setup(e){let t=N(``),n=N(``),r=N(``),a=N(``),o=N(``),s=N(!1),c=N(``),l=N(``),u=[{label:`Option 1`,value:`1`},{label:`Option 2`,value:`2`},{label:`Option 3`,value:`3`}];return(e,d)=>{let f=m,p=_,h=i;return v(),w(`section`,Y,[d[13]||=k(`h2`,null,`Form Elements`,-1),C(G,{code:`<v-text-field v-model="text" label="Label" />`},{default:E(()=>[C(f,{modelValue:t.value,"onUpdate:modelValue":d[0]||=e=>t.value=e,label:`Label`},null,8,[`modelValue`])]),_:1}),C(G,{code:`<v-text-field v-model="text" placeholder="Placeholder" />`},{default:E(()=>[C(f,{modelValue:n.value,"onUpdate:modelValue":d[1]||=e=>n.value=e,placeholder:`Enter something...`},null,8,[`modelValue`])]),_:1}),C(G,{code:`<v-text-field v-model="text" error error-text="Required field" />`},{default:E(()=>[C(f,{modelValue:r.value,"onUpdate:modelValue":d[2]||=e=>r.value=e,label:`With Error`,error:``,"error-text":`This field is required`},null,8,[`modelValue`])]),_:1}),C(G,{code:`<v-text-field v-model="text" type="textarea" :rows="3" label="Textarea" />`},{default:E(()=>[C(f,{modelValue:a.value,"onUpdate:modelValue":d[3]||=e=>a.value=e,type:`textarea`,rows:3,label:`Textarea`},null,8,[`modelValue`])]),_:1}),C(G,{code:Z},{default:E(()=>[C(p,{modelValue:o.value,"onUpdate:modelValue":d[4]||=e=>o.value=e,label:`Select`,options:u},null,8,[`modelValue`])]),_:1}),C(G,{code:`<v-checkbox v-model="checked" />`},{default:E(()=>[C(h,{modelValue:s.value,"onUpdate:modelValue":d[5]||=e=>s.value=e},null,8,[`modelValue`]),d[8]||=S(),k(`span`,null,`Checkbox (`+b(s.value?`checked`:`unchecked`)+`)`,1)]),_:1}),C(G,{code:`<v-checkbox indeterminate />`},{default:E(()=>[C(h,{indeterminate:``}),d[9]||=S(),d[10]||=k(`span`,null,`Indeterminate`,-1)]),_:1}),d[14]||=k(`h3`,null,`CSS: .form-row / .form-label`,-1),C(G,{code:`<div class="form-row">
  <div><label class="form-label">Name</label>
    <v-text-field ... /></div>
  <div><label class="form-label">Email</label>
    <v-text-field ... /></div>
</div>`},{default:E(()=>[k(`div`,X,[k(`div`,null,[d[11]||=k(`label`,{class:`form-label`},`Name`,-1),C(f,{modelValue:c.value,"onUpdate:modelValue":d[6]||=e=>c.value=e,placeholder:`Name`},null,8,[`modelValue`])]),k(`div`,null,[d[12]||=k(`label`,{class:`form-label`},`Email`,-1),C(f,{modelValue:l.value,"onUpdate:modelValue":d[7]||=e=>l.value=e,placeholder:`Email`},null,8,[`modelValue`])])])]),_:1})])}}}),ne={class:`ux-section`},re={style:{width:`100%`}},ie=T({__name:`UxFeedback`,setup(e){return(e,t)=>{let n=u,r=I,i=L;return v(),w(`section`,ne,[t[3]||=k(`h2`,null,`Feedback & Progress`,-1),C(G,{code:`<v-circular-progress indeterminate />
<v-circular-progress indeterminate class="sm" />`},{default:E(()=>[C(n,{indeterminate:``}),C(n,{indeterminate:``,class:`sm`}),t[0]||=k(`span`,{style:{"font-size":`0.8rem`,color:`var(--md-sys-color-on-surface-variant)`}},`default / .sm`,-1)]),_:1}),C(G,{code:`<v-circular-progress indeterminate class="primary" />
<v-circular-progress indeterminate class="error" />`},{default:E(()=>[C(n,{indeterminate:``,class:`primary`}),C(n,{indeterminate:``,class:`secondary`}),C(n,{indeterminate:``,class:`error`})]),_:1}),C(G,{code:`<progress-card label-html="Uploading <b>file.zip</b>" :value="65" />`},{default:E(()=>[C(r,{"label-html":`Uploading <b>file.zip</b>`,value:65})]),_:1}),t[4]||=k(`h3`,null,`CSS: .progress-track / .progress-fill`,-1),C(G,{code:`<div class="progress-track">
  <div class="progress-fill" :style="{ width: '60%' }" />
</div>`},{default:E(()=>[...t[1]||=[k(`div`,{style:{width:`100%`}},[k(`div`,{class:`progress-track`},[k(`div`,{class:`progress-fill`,style:{width:`60%`}})])],-1)]]),_:1}),t[5]||=k(`h3`,null,`<danger-action>`,-1),C(G,{code:`<danger-action label="Delete account" confirm-text="Are you sure?" @confirm="..." />`},{default:E(()=>[k(`div`,re,[C(i,{label:`Delete account`,"confirm-text":`Are you sure?`,onConfirm:()=>{}})])]),_:1}),t[6]||=k(`h3`,null,`CSS: .alert-danger / .alert-info / .alert-warning`,-1),C(G,{code:`<div class="alert-info show">Info alert message</div>
<div class="alert-danger show">Danger alert</div>
<div class="alert-warning show">Warning alert</div>`},{default:E(()=>[...t[2]||=[k(`div`,{style:{width:`100%`,display:`flex`,"flex-direction":`column`,gap:`8px`}},[k(`div`,{class:`alert-info show`},`Info: Something informational happened.`),k(`div`,{class:`alert-danger show`},[k(`svg`,{xmlns:`http://www.w3.org/2000/svg`,width:`20`,height:`20`,viewBox:`0 0 24 24`,fill:`none`,stroke:`currentColor`,"stroke-width":`2`},[k(`circle`,{cx:`12`,cy:`12`,r:`10`}),k(`line`,{x1:`15`,y1:`9`,x2:`9`,y2:`15`}),k(`line`,{x1:`9`,y1:`9`,x2:`15`,y2:`15`})]),k(`div`,{class:`alert-body`},`Danger: Something went wrong.`)])],-1)]]),_:1})])}}}),ae={class:`ux-section`},oe=`<v-modal v-if="show" @close="show = false">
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
</v-dropdown>`,ce=T({__name:`UxOverlays`,setup(t){let r=N(!1),i=N(!1),s=N(!1);return(t,c)=>{let l=n,u=a,d=o,p=f,m=h,g=e;return v(),w(`section`,ae,[c[19]||=k(`h2`,null,`Overlays`,-1),C(G,{code:oe},{default:E(()=>[C(l,{onClick:c[0]||=e=>r.value=!0},{default:E(()=>[...c[13]||=[S(`Open Modal`,-1)]]),_:1}),r.value?(v(),y(d,{key:0,onClose:c[3]||=e=>r.value=!1},{headline:E(()=>[...c[14]||=[S(`Modal Title`,-1)]]),content:E(()=>[...c[15]||=[k(`p`,null,`This is the modal content area. You can put any content here.`,-1)]]),actions:E(()=>[C(u,{onClick:c[1]||=e=>r.value=!1},{default:E(()=>[...c[16]||=[S(`Cancel`,-1)]]),_:1}),C(l,{onClick:c[2]||=e=>r.value=!1},{default:E(()=>[...c[17]||=[S(`Confirm`,-1)]]),_:1})]),_:1})):O(``,!0)]),_:1}),c[20]||=k(`h3`,null,`<v-dropdown> + .dropdown-item`,-1),C(G,{code:se},{default:E(()=>[C(p,{modelValue:i.value,"onUpdate:modelValue":c[9]||=e=>i.value=e},{trigger:E(()=>[C(u,{onClick:c[4]||=e=>i.value=!i.value},{default:E(()=>[...c[18]||=[S(`Open Dropdown`,-1)]]),_:1})]),default:E(()=>[k(`div`,{class:`dropdown-item`,onClick:c[5]||=e=>i.value=!1},`Action One`),k(`div`,{class:`dropdown-item`,onClick:c[6]||=e=>i.value=!1},`Action Two`),k(`div`,{class:`dropdown-item selected`,onClick:c[7]||=e=>i.value=!1},`Selected Item`),k(`div`,{class:`dropdown-item danger`,onClick:c[8]||=e=>i.value=!1},`Danger Item`)]),_:1},8,[`modelValue`])]),_:1}),C(G,{code:`<!-- Dropdown with icon button trigger -->
<v-dropdown v-model="open">
  <template #trigger>
    <v-icon-button>
      <i-material-symbols:more-horiz />
    </v-icon-button>
  </template>
  <div class="dropdown-item">Edit</div>
  <div class="dropdown-item danger">Delete</div>
</v-dropdown>`},{default:E(()=>[C(p,{modelValue:s.value,"onUpdate:modelValue":c[12]||=e=>s.value=e},{trigger:E(()=>[C(g,null,{default:E(()=>[C(m)]),_:1})]),default:E(()=>[k(`div`,{class:`dropdown-item`,onClick:c[10]||=e=>s.value=!1},`Edit`),k(`div`,{class:`dropdown-item danger`,onClick:c[11]||=e=>s.value=!1},`Delete`)]),_:1},8,[`modelValue`])]),_:1})])}}}),le=[`tabindex`],ue={key:0,class:`v-input-chip__icon`},de={class:`v-input-chip__label`},fe=[`disabled`,`aria-label`],pe=g(T({__name:`VInputChip`,props:{label:{default:``},selected:{type:Boolean,default:!1},disabled:{type:Boolean,default:!1},removeOnly:{type:Boolean,default:!1},ariaLabelRemove:{default:``}},emits:[`remove`,`click`],setup(e,{emit:t}){let n=e,r=t;function i(){!n.disabled&&!n.removeOnly&&r(`click`)}function a(){n.disabled||r(`remove`)}function o(e){(e.key===`Enter`||e.key===` `)&&(e.preventDefault(),i())}return(t,n)=>(v(),w(`div`,{class:x([`v-input-chip`,{"v-input-chip--selected":e.selected,"v-input-chip--disabled":e.disabled,"v-input-chip--remove-only":e.removeOnly}]),tabindex:e.disabled?-1:0,onClick:i,onKeydown:o},[t.$slots.default?(v(),w(`span`,ue,[A(t.$slots,`default`,{},void 0,!0)])):O(``,!0),k(`span`,de,b(e.label),1),k(`button`,{class:`v-input-chip__remove`,type:`button`,disabled:e.disabled,"aria-label":e.ariaLabelRemove||`Remove`,onClick:M(a,[`stop`])},[...n[0]||=[k(`svg`,{viewBox:`0 0 24 24`,width:`18`,height:`18`},[k(`path`,{d:`M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z`})],-1)]],8,fe)],42,le))}}),[[`__scopeId`,`data-v-aa119b53`]]),me={class:`ux-section`},he={class:`top-app-bar`,style:{width:`100%`}},ge={class:`actions`},_e=T({__name:`UxDataDisplay`,setup(t){let n=N(`all`);return(t,r)=>{let i=F,a=P,o=pe,s=te,l=e,u=c,d=h;return v(),w(`section`,me,[r[6]||=k(`h2`,null,`Chips & Data Display`,-1),r[7]||=k(`h3`,null,`<v-filter-chip> + <v-chip-set>`,-1),C(G,{code:`<v-chip-set>
  <v-filter-chip label="All" :selected="filter === 'all'" @click="filter = 'all'" />
  <v-filter-chip label="Active" :selected="filter === 'active'" @click="filter = 'active'" />
</v-chip-set>`},{default:E(()=>[C(a,null,{default:E(()=>[C(i,{label:`All`,selected:n.value===`all`,onClick:r[0]||=e=>n.value=`all`},null,8,[`selected`]),C(i,{label:`Active`,selected:n.value===`active`,onClick:r[1]||=e=>n.value=`active`},null,8,[`selected`]),C(i,{label:`Archived`,selected:n.value===`archived`,onClick:r[2]||=e=>n.value=`archived`},null,8,[`selected`])]),_:1})]),_:1}),r[8]||=k(`h3`,null,`<v-input-chip>`,-1),C(G,{code:`<v-input-chip label="Tag" @remove="..." />`},{default:E(()=>[C(o,{label:`Photo`,onRemove:()=>{}}),C(o,{label:`Video`,selected:``,onRemove:()=>{}}),C(o,{label:`Disabled`,disabled:``})]),_:1}),r[9]||=k(`h3`,null,`CSS: .card / .card.outlined`,-1),C(G,{code:`<div class="card">Default card</div>
<div class="card outlined">Outlined card</div>
<div class="card selected">Selected card</div>`},{default:E(()=>[...r[3]||=[k(`div`,{class:`card`,style:{flex:`1`}},`Default card content`,-1),k(`div`,{class:`card outlined`,style:{flex:`1`}},`Outlined card content`,-1),k(`div`,{class:`card selected`,style:{flex:`1`}},`Selected card content`,-1)]]),_:1}),r[10]||=k(`h3`,null,`CSS: .selectable-card`,-1),C(G,{code:`<div class="selectable-card">Normal</div>
<div class="selectable-card selected">Selected</div>
<div class="selectable-card selecting">Selecting</div>`},{default:E(()=>[...r[4]||=[k(`div`,{class:`selectable-card`,style:{padding:`12px`,flex:`1`}},`Normal`,-1),k(`div`,{class:`selectable-card selected`,style:{padding:`12px`,flex:`1`}},`Selected`,-1),k(`div`,{class:`selectable-card selecting`,style:{padding:`12px`,flex:`1`}},`Selecting`,-1)]]),_:1}),r[11]||=k(`h3`,null,`CSS: .top-app-bar`,-1),C(G,{code:`<div class="top-app-bar">
  <v-icon-button>...</v-icon-button>
  <div class="title">Page Title</div>
  <div class="actions">...</div>
</div>`},{default:E(()=>[k(`div`,he,[C(l,null,{default:E(()=>[C(s)]),_:1}),r[5]||=k(`div`,{class:`title`},`Page Title`,-1),k(`div`,ge,[C(l,null,{default:E(()=>[C(u)]),_:1}),C(l,null,{default:E(()=>[C(d)]),_:1})])])]),_:1})])}}}),ve={class:`ux-section`},ye={style:{display:`flex`,"flex-direction":`column`,gap:`8px`,width:`100%`}},be={style:{display:`flex`,gap:`16px`,"align-items":`flex-start`}},xe={key:0,class:`card`,style:{padding:`8px`}},Se={key:0,class:`card`,style:{padding:`8px`,overflow:`hidden`}},Ce={key:0,class:`card`,style:{padding:`8px`,overflow:`hidden`}},we={class:`nav`,style:{width:`200px`}},Te={class:`active`},Ee={class:`icon`},De={class:`icon`},$={class:`icon`},Oe=T({__name:`UxCssUtilities`,setup(e){let n=N(!0),i=N(3);return(e,o)=>{let s=a,c=l,u=d,f=r,p=t;return v(),w(`section`,ve,[o[12]||=k(`h2`,null,`CSS Utilities`,-1),o[13]||=k(`h3`,null,`.skeleton-text / .skeleton-image`,-1),C(G,{code:`<div class="skeleton-text" style="width: 60%" />
<div class="skeleton-text lg" style="width: 40%" />
<div class="skeleton-image lg" />
<div class="skeleton-checkbox" />`},{default:E(()=>[...o[1]||=[k(`div`,{style:{display:`flex`,gap:`12px`,"align-items":`center`,width:`100%`}},[k(`div`,{class:`skeleton-image lg`}),k(`div`,{style:{flex:`1`,display:`flex`,"flex-direction":`column`,gap:`8px`}},[k(`div`,{class:`skeleton-text`,style:{width:`70%`}}),k(`div`,{class:`skeleton-text lg`,style:{width:`45%`}})]),k(`div`,{class:`skeleton-checkbox`})],-1)]]),_:1}),o[14]||=k(`h3`,null,`.nowrap`,-1),C(G,{code:`<span class="nowrap">Text that won't wrap</span>`},{default:E(()=>[...o[2]||=[k(`span`,{class:`nowrap`},`This text will not wrap to a new line, no matter what.`,-1)]]),_:1}),o[15]||=k(`h3`,null,`Vue Transitions: fade / width / height`,-1),C(G,{code:`<transition name="fade">
  <div v-if="show">Fades in/out</div>
</transition>

<transition name="width">
  <div v-if="show">Width transition</div>
</transition>

<transition name="height">
  <div v-if="show">Height transition</div>
</transition>`},{default:E(()=>[k(`div`,ye,[C(s,{onClick:o[0]||=e=>n.value=!n.value},{default:E(()=>[S(` Toggle (`+b(n.value?`visible`:`hidden`)+`) `,1)]),_:1}),k(`div`,be,[k(`div`,null,[o[3]||=k(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`fade:`,-1),C(j,{name:`fade`},{default:E(()=>[n.value?(v(),w(`div`,xe,`Fade`)):O(``,!0)]),_:1})]),k(`div`,null,[o[4]||=k(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`width:`,-1),C(j,{name:`width`},{default:E(()=>[n.value?(v(),w(`div`,Se,`Width`)):O(``,!0)]),_:1})]),k(`div`,null,[o[5]||=k(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`height:`,-1),C(j,{name:`height`},{default:E(()=>[n.value?(v(),w(`div`,Ce,`Height`)):O(``,!0)]),_:1})])])])]),_:1}),o[16]||=k(`h3`,null,`.surface-card`,-1),C(G,{code:`<div class="surface-card">Surface card with background</div>`},{default:E(()=>[...o[6]||=[k(`div`,{class:`surface-card`,style:{flex:`1`}},`Surface card content with default padding`,-1)]]),_:1}),o[17]||=k(`h3`,null,`.nav (sidebar navigation)`,-1),C(G,{code:`<ul class="nav">
  <li class="active">
    <div class="icon">📁</div>
    <div class="title">Files</div>
    <div class="count">12</div>
  </li>
</ul>`},{default:E(()=>[k(`ul`,we,[k(`li`,Te,[k(`div`,Ee,[C(c)]),o[7]||=k(`div`,{class:`title`},`Files`,-1),o[8]||=k(`div`,{class:`count`},`12`,-1)]),k(`li`,null,[k(`div`,De,[C(u)]),o[9]||=k(`div`,{class:`title`},`Images`,-1),o[10]||=k(`div`,{class:`count`},`48`,-1)]),k(`li`,null,[k(`div`,$,[C(f)]),o[11]||=k(`div`,{class:`title`},`Audio`,-1)])])]),_:1}),o[18]||=k(`h3`,null,`.pagination`,-1),C(G,{code:`<v-pagination :total="100" :limit="10" :page="3" :go="goToPage" />`},{default:E(()=>[C(p,{total:100,limit:10,page:i.value,go:e=>i.value=e},null,8,[`page`,`go`])]),_:1})])}}}),ke={class:`ux-md-editor`},Ae={class:`toolbar`},je={class:`editor-frame`},Me=g(T({__name:`UxMarkdownEditor`,setup(e){let t=N(`# 产品设计评审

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
`),n=N(document.documentElement.classList.contains(`dark`));function r(){n.value=!n.value,document.documentElement.classList.toggle(`dark`,n.value),ee.emit(`color_mode_changed`)}return(e,i)=>(v(),w(`section`,ke,[i[1]||=k(`h2`,null,`MarkdownEditor (Live Preview)`,-1),i[2]||=k(`p`,{class:`hint`},[S(` 光标所在元素显示原始 Markdown 标记，移开后原地渲染；空行输入 `),k(`code`,null,`/`),S(` 呼出块插入菜单。 `)],-1),k(`div`,Ae,[k(`button`,{type:`button`,onClick:r},b(n.value?`☀️ Light`:`🌙 Dark`),1)]),k(`div`,je,[C(R,{modelValue:t.value,"onUpdate:modelValue":i[0]||=e=>t.value=e,placeholder:`Write markdown... (input / for blocks)`},null,8,[`modelValue`])])]))}}),[[`__scopeId`,`data-v-8f4d67fe`]]),Ne={class:`ux-page`},Pe={class:`ux-main`},Fe=g(T({__name:`UxView`,setup(e){return(e,t)=>(v(),w(`div`,Ne,[t[0]||=k(`header`,{class:`ux-header`},[k(`h1`,null,`UI Component Library`),k(`p`,null,`Base components and reusable CSS patterns. All components are globally registered with V-prefix.`)],-1),k(`main`,Pe,[C(J),C(Q),C(ie),C(ce),C(_e),C(Oe),C(Me)])]))}}),[[`__scopeId`,`data-v-b578e6b5`]]);export{Fe as default};