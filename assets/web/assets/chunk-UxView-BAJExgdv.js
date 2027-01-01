import{L as e,Ln as t,Mn as n,Nn as r,Nu as i,W as a,ao as o,ca as s,cl as c,co as l,do as u,ga as d,io as f,la as p,ot as m,tn as h,ua as g,uo as _,ya as ee,zn as v}from"./chunk-full-app-R0PUGSSt.js";import{A as y,At as b,I as x,L as S,M as C,N as w,Nt as T,St as E,T as te,et as D,j as O,m as k,mt as A,rt as j,vt as M,z as N}from"./chunk-framework-C3Q4n2MY.js";import{O as P}from"./chunk-shared-sNIXYFgr.js";import{t as F}from"./chunk-VChipSet-w7c7z8Cg.js";import{n as I,t as L}from"./chunk-DangerAction-u8Uy1emA.js";import{t as R}from"./chunk-MarkdownEditor-DZl9Dtsv.js";var z=[`aria-hidden`];function B(e,t){return D(),w(`svg`,{"aria-hidden":e.$attrs.role||e.$attrs[`aria-label`]||e.$attrs[`aria-labelledby`]?void 0:`true`,viewBox:`0 0 24 24`,width:`1.2em`,height:`1.2em`},[...t[0]||=[y(`path`,{fill:`currentColor`,d:`M10.825 22q-.675 0-1.162-.45t-.588-1.1L8.85 18.8q-.325-.125-.612-.3t-.563-.375l-1.55.65q-.625.275-1.25.05t-.975-.8l-1.175-2.05q-.35-.575-.2-1.225t.675-1.075l1.325-1Q4.5 12.5 4.5 12.337v-.675q0-.162.025-.337l-1.325-1Q2.675 9.9 2.525 9.25t.2-1.225L3.9 5.975q.35-.575.975-.8t1.25.05l1.55.65q.275-.2.575-.375t.6-.3l.225-1.65q.1-.65.588-1.1T10.825 2h2.35q.675 0 1.163.45t.587 1.1l.225 1.65q.325.125.613.3t.562.375l1.55-.65q.625-.275 1.25-.05t.975.8l1.175 2.05q.35.575.2 1.225t-.675 1.075l-1.325 1q.025.175.025.338v.674q0 .163-.05.338l1.325 1q.525.425.675 1.075t-.2 1.225l-1.2 2.05q-.35.575-.975.8t-1.25-.05l-1.5-.65q-.275.2-.575.375t-.6.3l-.225 1.65q-.1.65-.587 1.1t-1.163.45zm1.225-6.5q1.45 0 2.475-1.025T15.55 12t-1.025-2.475T12.05 8.5q-1.475 0-2.488 1.025T8.55 12t1.013 2.475T12.05 15.5`},null,-1)]],8,z)}var V=M({name:`material-symbols-settings-rounded`,render:B}),H={class:`ux-item`},U={class:`ux-demo`},W={class:`ux-code`},G=c(N({__name:`UxCodeBlock`,props:{code:{}},setup(e){return(t,n)=>(D(),w(`div`,H,[y(`div`,U,[j(t.$slots,`default`,{},void 0,!0)]),y(`pre`,W,[y(`code`,null,T(e.code),1)])]))}}),[[`__scopeId`,`data-v-209d99ba`]]),K={class:`ux-section`},q={class:`button-group`},J=N({__name:`UxButtons`,setup(e){let t=E(`a`);return(e,n)=>{let r=o,i=f,a=V,s=_,c=v,u=l;return D(),w(`section`,K,[n[10]||=y(`h2`,null,`Buttons`,-1),S(G,{code:`<v-filled-button>Primary</v-filled-button>`},{default:A(()=>[S(r,null,{default:A(()=>[...n[3]||=[x(`Primary`,-1)]]),_:1}),S(r,{disabled:``},{default:A(()=>[...n[4]||=[x(`Disabled`,-1)]]),_:1}),S(r,{loading:!0},{default:A(()=>[...n[5]||=[x(`Loading`,-1)]]),_:1})]),_:1}),S(G,{code:`<v-outlined-button>Secondary</v-outlined-button>`},{default:A(()=>[S(i,null,{default:A(()=>[...n[6]||=[x(`Secondary`,-1)]]),_:1}),S(i,{disabled:``},{default:A(()=>[...n[7]||=[x(`Disabled`,-1)]]),_:1}),S(i,{loading:!0},{default:A(()=>[...n[8]||=[x(`Loading`,-1)]]),_:1})]),_:1}),S(G,{code:`<v-outlined-button class="danger">Danger</v-outlined-button>`},{default:A(()=>[S(i,{class:`danger`},{default:A(()=>[...n[9]||=[x(`Danger`,-1)]]),_:1})]),_:1}),S(G,{code:`<v-icon-button :aria-label="$t('settings')">
  <i-material-symbols:settings-rounded />
</v-icon-button>`},{default:A(()=>[S(s,{"aria-label":e.$t(`settings`)},{default:A(()=>[S(a)]),_:1},8,[`aria-label`]),S(s,{"aria-label":e.$t(`edit`)},{default:A(()=>[S(c)]),_:1},8,[`aria-label`]),S(s,{"aria-label":e.$t(`delete`)},{default:A(()=>[S(u)]),_:1},8,[`aria-label`]),S(s,{"aria-label":e.$t(`loading`),loading:!0},null,8,[`aria-label`])]),_:1}),n[11]||=y(`h3`,null,`.button-group`,-1),S(G,{code:`<div class="button-group">
  <button :class="{ selected: active === 'a' }">A</button>
  <button :class="{ selected: active === 'b' }">B</button>
</div>`},{default:A(()=>[y(`div`,q,[y(`button`,{class:b({selected:t.value===`a`}),onClick:n[0]||=e=>t.value=`a`},`Option A`,2),y(`button`,{class:b({selected:t.value===`b`}),onClick:n[1]||=e=>t.value=`b`},`Option B`,2),y(`button`,{class:b({selected:t.value===`c`}),onClick:n[2]||=e=>t.value=`c`},`Option C`,2)])]),_:1})])}}}),Y={class:`ux-section`},X={class:`form-row`,style:{width:`100%`}},Z=`<v-select v-model="val" label="Select" :options="[
  { label: 'Option 1', value: '1' },
  { label: 'Option 2', value: '2' },
]" />`,Q=N({__name:`UxForms`,setup(e){let t=E(``),r=E(``),i=E(``),o=E(``),s=E(``),c=E(!1),l=E(``),u=E(``),f=[{label:`Option 1`,value:`1`},{label:`Option 2`,value:`2`},{label:`Option 3`,value:`3`}];return(e,p)=>{let m=n,h=a,g=d;return D(),w(`section`,Y,[p[13]||=y(`h2`,null,`Form Elements`,-1),S(G,{code:`<v-text-field v-model="text" label="Label" />`},{default:A(()=>[S(m,{modelValue:t.value,"onUpdate:modelValue":p[0]||=e=>t.value=e,label:`Label`},null,8,[`modelValue`])]),_:1}),S(G,{code:`<v-text-field v-model="text" placeholder="Placeholder" />`},{default:A(()=>[S(m,{modelValue:r.value,"onUpdate:modelValue":p[1]||=e=>r.value=e,placeholder:`Enter something...`},null,8,[`modelValue`])]),_:1}),S(G,{code:`<v-text-field v-model="text" error error-text="Required field" />`},{default:A(()=>[S(m,{modelValue:i.value,"onUpdate:modelValue":p[2]||=e=>i.value=e,label:`With Error`,error:``,"error-text":`This field is required`},null,8,[`modelValue`])]),_:1}),S(G,{code:`<v-text-field v-model="text" type="textarea" :rows="3" label="Textarea" />`},{default:A(()=>[S(m,{modelValue:o.value,"onUpdate:modelValue":p[3]||=e=>o.value=e,type:`textarea`,rows:3,label:`Textarea`},null,8,[`modelValue`])]),_:1}),S(G,{code:Z},{default:A(()=>[S(h,{modelValue:s.value,"onUpdate:modelValue":p[4]||=e=>s.value=e,label:`Select`,options:f},null,8,[`modelValue`])]),_:1}),S(G,{code:`<v-checkbox v-model="checked" />`},{default:A(()=>[S(g,{label:e.$t(`a11y.select_item`),modelValue:c.value,"onUpdate:modelValue":p[5]||=e=>c.value=e},null,8,[`label`,`modelValue`]),p[8]||=x(),y(`span`,null,`Checkbox (`+T(c.value?`checked`:`unchecked`)+`)`,1)]),_:1}),S(G,{code:`<v-checkbox indeterminate />`},{default:A(()=>[S(g,{label:e.$t(`a11y.select_item`),indeterminate:``},null,8,[`label`]),p[9]||=x(),p[10]||=y(`span`,null,`Indeterminate`,-1)]),_:1}),p[14]||=y(`h3`,null,`CSS: .form-row / .form-label`,-1),S(G,{code:`<div class="form-row">
  <div><label class="form-label">Name</label>
    <v-text-field ... /></div>
  <div><label class="form-label">Email</label>
    <v-text-field ... /></div>
</div>`},{default:A(()=>[y(`div`,X,[y(`div`,null,[p[11]||=y(`label`,{class:`form-label`},`Name`,-1),S(m,{modelValue:l.value,"onUpdate:modelValue":p[6]||=e=>l.value=e,placeholder:`Name`},null,8,[`modelValue`])]),y(`div`,null,[p[12]||=y(`label`,{class:`form-label`},`Email`,-1),S(m,{modelValue:u.value,"onUpdate:modelValue":p[7]||=e=>u.value=e,placeholder:`Email`},null,8,[`modelValue`])])])]),_:1})])}}}),ne={class:`ux-section`},re={style:{width:`100%`}},ie=N({__name:`UxFeedback`,setup(e){return(e,t)=>{let n=u,r=I,i=L;return D(),w(`section`,ne,[t[4]||=y(`h2`,null,`Feedback & Progress`,-1),S(G,{code:`<v-circular-progress indeterminate />
<v-circular-progress indeterminate class="sm" />`},{default:A(()=>[S(n,{indeterminate:``}),S(n,{indeterminate:``,class:`sm`}),t[0]||=y(`span`,{style:{"font-size":`0.8rem`,color:`var(--md-sys-color-on-surface-variant)`}},`default / .sm`,-1)]),_:1}),S(G,{code:`<v-circular-progress indeterminate class="primary" />
<v-circular-progress indeterminate class="error" />`},{default:A(()=>[S(n,{indeterminate:``,class:`primary`}),S(n,{indeterminate:``,class:`secondary`}),S(n,{indeterminate:``,class:`error`})]),_:1}),S(G,{code:`<progress-card :value="65">Uploading <b>file.zip</b></progress-card>`},{default:A(()=>[S(r,{value:65},{default:A(()=>[...t[1]||=[x(`Uploading `,-1),y(`b`,null,`file.zip`,-1)]]),_:1})]),_:1}),t[5]||=y(`h3`,null,`CSS: .progress-track / .progress-fill`,-1),S(G,{code:`<div class="progress-track">
  <div class="progress-fill" :style="{ width: '60%' }" />
</div>`},{default:A(()=>[...t[2]||=[y(`div`,{style:{width:`100%`}},[y(`div`,{class:`progress-track`},[y(`div`,{class:`progress-fill`,style:{width:`60%`}})])],-1)]]),_:1}),t[6]||=y(`h3`,null,`<danger-action>`,-1),S(G,{code:`<danger-action label="Delete account" confirm-text="Are you sure?" @confirm="..." />`},{default:A(()=>[y(`div`,re,[S(i,{label:`Delete account`,"confirm-text":`Are you sure?`,onConfirm:()=>{}})])]),_:1}),t[7]||=y(`h3`,null,`CSS: .alert-danger / .alert-info / .alert-warning`,-1),S(G,{code:`<div class="alert-info show">Info alert message</div>
<div class="alert-danger show">Danger alert</div>
<div class="alert-warning show">Warning alert</div>`},{default:A(()=>[...t[3]||=[y(`div`,{style:{width:`100%`,display:`flex`,"flex-direction":`column`,gap:`8px`}},[y(`div`,{class:`alert-info show`},`Info: Something informational happened.`),y(`div`,{class:`alert-danger show`},[y(`svg`,{"aria-hidden":`true`,xmlns:`http://www.w3.org/2000/svg`,width:`20`,height:`20`,viewBox:`0 0 24 24`,fill:`none`,stroke:`currentColor`,"stroke-width":`2`},[y(`circle`,{cx:`12`,cy:`12`,r:`10`}),y(`line`,{x1:`15`,y1:`9`,x2:`9`,y2:`15`}),y(`line`,{x1:`9`,y1:`9`,x2:`15`,y2:`15`})]),y(`div`,{class:`alert-body`},`Danger: Something went wrong.`)])],-1)]]),_:1})])}}}),ae={class:`ux-section`},oe=`<v-modal v-if="show" @close="show = false">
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
</v-dropdown>`,ce=N({__name:`UxOverlays`,setup(e){let t=E(!1),n=E(!1),i=E(!1);return(e,a)=>{let s=o,c=f,l=r,u=ee,d=h,p=_;return D(),w(`section`,ae,[a[19]||=y(`h2`,null,`Overlays`,-1),S(G,{code:oe},{default:A(()=>[S(s,{onClick:a[0]||=e=>t.value=!0},{default:A(()=>[...a[13]||=[x(`Open Modal`,-1)]]),_:1}),t.value?(D(),O(l,{key:0,onClose:a[3]||=e=>t.value=!1},{headline:A(()=>[...a[14]||=[x(`Modal Title`,-1)]]),content:A(()=>[...a[15]||=[y(`p`,null,`This is the modal content area. You can put any content here.`,-1)]]),actions:A(()=>[S(c,{onClick:a[1]||=e=>t.value=!1},{default:A(()=>[...a[16]||=[x(`Cancel`,-1)]]),_:1}),S(s,{onClick:a[2]||=e=>t.value=!1},{default:A(()=>[...a[17]||=[x(`Confirm`,-1)]]),_:1})]),_:1})):C(``,!0)]),_:1}),a[20]||=y(`h3`,null,`<v-dropdown> + .dropdown-item`,-1),S(G,{code:se},{default:A(()=>[S(u,{modelValue:n.value,"onUpdate:modelValue":a[9]||=e=>n.value=e},{trigger:A(()=>[S(c,{onClick:a[4]||=e=>n.value=!n.value},{default:A(()=>[...a[18]||=[x(`Open Dropdown`,-1)]]),_:1})]),default:A(()=>[y(`button`,{type:`button`,class:`dropdown-item`,onClick:a[5]||=e=>n.value=!1},`Action One`),y(`button`,{type:`button`,class:`dropdown-item`,onClick:a[6]||=e=>n.value=!1},`Action Two`),y(`button`,{type:`button`,class:`dropdown-item selected`,onClick:a[7]||=e=>n.value=!1},`Selected Item`),y(`button`,{type:`button`,class:`dropdown-item danger`,onClick:a[8]||=e=>n.value=!1},`Danger Item`)]),_:1},8,[`modelValue`])]),_:1}),S(G,{code:`<!-- Dropdown with icon button trigger -->
<v-dropdown v-model="open">
  <template #trigger>
    <v-icon-button :aria-label="$t('actions')">
      <i-material-symbols:more-horiz />
    </v-icon-button>
  </template>
  <div class="dropdown-item">Edit</div>
  <div class="dropdown-item danger">Delete</div>
</v-dropdown>`},{default:A(()=>[S(u,{modelValue:i.value,"onUpdate:modelValue":a[12]||=e=>i.value=e},{trigger:A(()=>[S(p,{"aria-label":e.$t(`actions`)},{default:A(()=>[S(d)]),_:1},8,[`aria-label`])]),default:A(()=>[y(`button`,{type:`button`,class:`dropdown-item`,onClick:a[10]||=e=>i.value=!1},`Edit`),y(`button`,{type:`button`,class:`dropdown-item danger`,onClick:a[11]||=e=>i.value=!1},`Delete`)]),_:1},8,[`modelValue`])]),_:1})])}}}),le=[`tabindex`],ue={key:0,class:`v-input-chip__icon`},de={class:`v-input-chip__label`},fe=[`disabled`,`aria-label`],pe=c(N({__name:`VInputChip`,props:{label:{default:``},selected:{type:Boolean,default:!1},disabled:{type:Boolean,default:!1},removeOnly:{type:Boolean,default:!1},ariaLabelRemove:{default:``}},emits:[`remove`,`click`],setup(e,{emit:t}){let n=e,r=t;function i(){!n.disabled&&!n.removeOnly&&r(`click`)}function a(){n.disabled||r(`remove`)}function o(e){(e.key===`Enter`||e.key===` `)&&(e.preventDefault(),i())}return(t,n)=>(D(),w(`div`,{class:b([`v-input-chip`,{"v-input-chip--selected":e.selected,"v-input-chip--disabled":e.disabled,"v-input-chip--remove-only":e.removeOnly}]),tabindex:e.disabled?-1:0,onClick:i,onKeydown:o},[t.$slots.default?(D(),w(`span`,ue,[j(t.$slots,`default`,{},void 0,!0)])):C(``,!0),y(`span`,de,T(e.label),1),y(`button`,{class:`v-input-chip__remove`,type:`button`,disabled:e.disabled,"aria-label":e.ariaLabelRemove||`Remove`,onClick:te(a,[`stop`])},[...n[0]||=[y(`svg`,{"aria-hidden":`true`,viewBox:`0 0 24 24`,width:`18`,height:`18`},[y(`path`,{d:`M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z`})],-1)]],8,fe)],42,le))}}),[[`__scopeId`,`data-v-b97d355f`]]),me={class:`ux-section`},he={class:`top-app-bar`,style:{width:`100%`}},ge={class:`actions`},_e=N({__name:`UxDataDisplay`,setup(e){let n=E(`all`);return(e,r)=>{let i=P,a=F,o=pe,s=t,c=_,l=m,u=h;return D(),w(`section`,me,[r[6]||=y(`h2`,null,`Chips & Data Display`,-1),r[7]||=y(`h3`,null,`<v-filter-chip> + <v-chip-set>`,-1),S(G,{code:`<v-chip-set>
  <v-filter-chip label="All" :selected="filter === 'all'" @click="filter = 'all'" />
  <v-filter-chip label="Active" :selected="filter === 'active'" @click="filter = 'active'" />
</v-chip-set>`},{default:A(()=>[S(a,null,{default:A(()=>[S(i,{label:`All`,selected:n.value===`all`,onClick:r[0]||=e=>n.value=`all`},null,8,[`selected`]),S(i,{label:`Active`,selected:n.value===`active`,onClick:r[1]||=e=>n.value=`active`},null,8,[`selected`]),S(i,{label:`Archived`,selected:n.value===`archived`,onClick:r[2]||=e=>n.value=`archived`},null,8,[`selected`])]),_:1})]),_:1}),r[8]||=y(`h3`,null,`<v-input-chip>`,-1),S(G,{code:`<v-input-chip label="Tag" @remove="..." />`},{default:A(()=>[S(o,{label:`Photo`,onRemove:()=>{}}),S(o,{label:`Video`,selected:``,onRemove:()=>{}}),S(o,{label:`Disabled`,disabled:``})]),_:1}),r[9]||=y(`h3`,null,`CSS: .card / .card.outlined`,-1),S(G,{code:`<div class="card">Default card</div>
<div class="card outlined">Outlined card</div>
<div class="card selected">Selected card</div>`},{default:A(()=>[...r[3]||=[y(`div`,{class:`card`,style:{flex:`1`}},`Default card content`,-1),y(`div`,{class:`card outlined`,style:{flex:`1`}},`Outlined card content`,-1),y(`div`,{class:`card selected`,style:{flex:`1`}},`Selected card content`,-1)]]),_:1}),r[10]||=y(`h3`,null,`CSS: .selectable-card`,-1),S(G,{code:`<div class="selectable-card">Normal</div>
<div class="selectable-card selected">Selected</div>
<div class="selectable-card selecting">Selecting</div>`},{default:A(()=>[...r[4]||=[y(`div`,{class:`selectable-card`,style:{padding:`12px`,flex:`1`}},`Normal`,-1),y(`div`,{class:`selectable-card selected`,style:{padding:`12px`,flex:`1`}},`Selected`,-1),y(`div`,{class:`selectable-card selecting`,style:{padding:`12px`,flex:`1`}},`Selecting`,-1)]]),_:1}),r[11]||=y(`h3`,null,`CSS: .top-app-bar`,-1),S(G,{code:`<div class="top-app-bar">
  <v-icon-button :aria-label="$t('back')">...</v-icon-button>
  <div class="title">Page Title</div>
  <div class="actions">...</div>
</div>`},{default:A(()=>[y(`div`,he,[S(c,{"aria-label":e.$t(`back`)},{default:A(()=>[S(s)]),_:1},8,[`aria-label`]),r[5]||=y(`div`,{class:`title`},`Page Title`,-1),y(`div`,ge,[S(c,{"aria-label":e.$t(`search`)},{default:A(()=>[S(l)]),_:1},8,[`aria-label`]),S(c,{"aria-label":e.$t(`actions`)},{default:A(()=>[S(u)]),_:1},8,[`aria-label`])])])]),_:1})])}}}),ve={class:`ux-section`},ye={style:{display:`flex`,"flex-direction":`column`,gap:`8px`,width:`100%`}},be={style:{display:`flex`,gap:`16px`,"align-items":`flex-start`}},xe={key:0,class:`card`,style:{padding:`8px`}},Se={key:0,class:`card`,style:{padding:`8px`,overflow:`hidden`}},Ce={key:0,class:`card`,style:{padding:`8px`,overflow:`hidden`}},we={class:`nav`,style:{width:`200px`}},Te={class:`active`},Ee={class:`icon`},De={class:`icon`},$={class:`icon`},Oe=N({__name:`UxCssUtilities`,setup(t){let n=E(!0),r=E(3);return(t,i)=>{let a=f,o=g,c=s,l=p,u=e;return D(),w(`section`,ve,[i[12]||=y(`h2`,null,`CSS Utilities`,-1),i[13]||=y(`h3`,null,`.skeleton-text / .skeleton-image`,-1),S(G,{code:`<div class="skeleton-text" style="width: 60%" />
<div class="skeleton-text lg" style="width: 40%" />
<div class="skeleton-image lg" />
<div class="skeleton-checkbox" />`},{default:A(()=>[...i[1]||=[y(`div`,{style:{display:`flex`,gap:`12px`,"align-items":`center`,width:`100%`}},[y(`div`,{class:`skeleton-image lg`}),y(`div`,{style:{flex:`1`,display:`flex`,"flex-direction":`column`,gap:`8px`}},[y(`div`,{class:`skeleton-text`,style:{width:`70%`}}),y(`div`,{class:`skeleton-text lg`,style:{width:`45%`}})]),y(`div`,{class:`skeleton-checkbox`})],-1)]]),_:1}),i[14]||=y(`h3`,null,`.nowrap`,-1),S(G,{code:`<span class="nowrap">Text that won't wrap</span>`},{default:A(()=>[...i[2]||=[y(`span`,{class:`nowrap`},`This text will not wrap to a new line, no matter what.`,-1)]]),_:1}),i[15]||=y(`h3`,null,`Vue Transitions: fade / width / height`,-1),S(G,{code:`<transition name="fade">
  <div v-if="show">Fades in/out</div>
</transition>

<transition name="width">
  <div v-if="show">Width transition</div>
</transition>

<transition name="height">
  <div v-if="show">Height transition</div>
</transition>`},{default:A(()=>[y(`div`,ye,[S(a,{onClick:i[0]||=e=>n.value=!n.value},{default:A(()=>[x(` Toggle (`+T(n.value?`visible`:`hidden`)+`) `,1)]),_:1}),y(`div`,be,[y(`div`,null,[i[3]||=y(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`fade:`,-1),S(k,{name:`fade`},{default:A(()=>[n.value?(D(),w(`div`,xe,`Fade`)):C(``,!0)]),_:1})]),y(`div`,null,[i[4]||=y(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`width:`,-1),S(k,{name:`width`},{default:A(()=>[n.value?(D(),w(`div`,Se,`Width`)):C(``,!0)]),_:1})]),y(`div`,null,[i[5]||=y(`div`,{style:{"font-size":`0.75rem`,"margin-bottom":`4px`,color:`var(--md-sys-color-on-surface-variant)`}},`height:`,-1),S(k,{name:`height`},{default:A(()=>[n.value?(D(),w(`div`,Ce,`Height`)):C(``,!0)]),_:1})])])])]),_:1}),i[16]||=y(`h3`,null,`.surface-card`,-1),S(G,{code:`<div class="surface-card">Surface card with background</div>`},{default:A(()=>[...i[6]||=[y(`div`,{class:`surface-card`,style:{flex:`1`}},`Surface card content with default padding`,-1)]]),_:1}),i[17]||=y(`h3`,null,`.nav (sidebar navigation)`,-1),S(G,{code:`<ul class="nav">
  <li class="active">
    <div class="icon">📁</div>
    <div class="title">Files</div>
    <div class="count">12</div>
  </li>
</ul>`},{default:A(()=>[y(`ul`,we,[y(`li`,Te,[y(`div`,Ee,[S(o)]),i[7]||=y(`div`,{class:`title`},`Files`,-1),i[8]||=y(`div`,{class:`count`},`12`,-1)]),y(`li`,null,[y(`div`,De,[S(c)]),i[9]||=y(`div`,{class:`title`},`Images`,-1),i[10]||=y(`div`,{class:`count`},`48`,-1)]),y(`li`,null,[y(`div`,$,[S(l)]),i[11]||=y(`div`,{class:`title`},`Audio`,-1)])])]),_:1}),i[18]||=y(`h3`,null,`.pagination`,-1),S(G,{code:`<v-pagination :total="100" :limit="10" :page="3" :go="goToPage" />`},{default:A(()=>[S(u,{total:100,limit:10,page:r.value,go:e=>r.value=e},null,8,[`page`,`go`])]),_:1})])}}}),ke={class:`ux-md-editor`},Ae={class:`toolbar`},je={class:`editor-frame`},Me=c(N({__name:`UxMarkdownEditor`,setup(e){let t=E(`# 产品设计评审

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
`),n=E(document.documentElement.classList.contains(`dark`));function r(){n.value=!n.value,document.documentElement.classList.toggle(`dark`,n.value),i.emit(`color_mode_changed`)}return(e,i)=>(D(),w(`section`,ke,[i[1]||=y(`h2`,null,`MarkdownEditor (Live Preview)`,-1),i[2]||=y(`p`,{class:`hint`},[x(` 光标所在元素显示原始 Markdown 标记，移开后原地渲染；空行输入 `),y(`code`,null,`/`),x(` 呼出块插入菜单。 `)],-1),y(`div`,Ae,[y(`button`,{type:`button`,onClick:r},T(n.value?`☀️ Light`:`🌙 Dark`),1)]),y(`div`,je,[S(R,{modelValue:t.value,"onUpdate:modelValue":i[0]||=e=>t.value=e,placeholder:`Write markdown... (input / for blocks)`},null,8,[`modelValue`])])]))}}),[[`__scopeId`,`data-v-90c516ec`]]),Ne={class:`ux-page`},Pe={class:`ux-main`},Fe=c(N({__name:`UxView`,setup(e){return(e,t)=>(D(),w(`div`,Ne,[t[0]||=y(`header`,{class:`ux-header`},[y(`h1`,null,`UI Component Library`),y(`p`,null,`Base components and reusable CSS patterns. All components are globally registered with V-prefix.`)],-1),y(`main`,Pe,[S(J),S(Q),S(ie),S(ce),S(_e),S(Oe),S(Me)])]))}}),[[`__scopeId`,`data-v-b578e6b5`]]);export{Fe as default};