import{r as e,t}from"./chunk-native-invoke-DYRnWgQ8.js";import{a as n,r}from"./index-BKgExhHS.js";import{C as i,K as a,c as o,i as s,q as c}from"./chunk-gql-client-CjaXXnQ-.js";import{a as l,o as u}from"./chunk-client-id-JJHYexBT.js";import{W as d,ct as f,d as p,lt as m,n as h,z as g}from"./chunk-http-BdDbcF7-.js";import{_}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{A as v,F as y,L as b,j as x,tt as S,x as C}from"./chunk-_plugin-vue_export-helper-VlZWXiHw.js";import{t as ee}from"./chunk-websocket-crypto-9KrpI4Dp.js";var w=`
  fragment MountFragment on Mount {
    id
    name
    path
    mountPoint
    fsType
    totalBytes
    usedBytes
    freeBytes
    remote
    alias
    driveType
    diskId
    label
    diskModel
  }
`,T=`
  fragment TagFragment on Tag {
    id
    name
    count
  }
`,E=`
  fragment TagSubFragment on Tag {
    id
    name
  }
`,te=`
  fragment AudioItemFragment on AudioItem {
    mediaId
    title
    artist
    path
    durationMs
  }
`,ne=`
  fragment AppFragment on App {
    clientId
    urlToken
    httpPort
    httpsPort
    appDir
    deviceName
    deviceType
    capabilities
    access
    downloadsDir
    developerMode
    debug
  }
`,D=`
  fragment ChatItemFragment on ChatItem {
    id
    fromId
    toId
    channelId
    createdAt
    content { ... on ChatMessageContent { __typename text format linkPreviews { url title description image imageWidth imageHeight siteName domain createdAt } items { type attachment { id uri size durationMs width height summary fileName } } } ... on ChatShareContent { __typename shareId urlToken peerInfo { id ip port } name itemCount totalSize expiresAt } }
    status
    deliveryResults { peerId peerName error }
  }
`,O=`
  fragment SmsFragment on Sms {
    id
    body
    address
    serviceCenter
    sentAt
    type
    threadId
    subscriptionId
    isMms
    attachments {
      path
      contentType
      name
    }
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,k=`
  fragment SmsConversationFragment on SmsConversation {
    id
    address
    snippet
    lastMessageAt
    messageCount
    read
  }
`,A=`
  fragment SmsConversationWithAddressesFragment on SmsConversation {
    id
    address
    addresses
    snippet
    lastMessageAt
    messageCount
    read
  }
`,j=`
  fragment ContactFragment on Contact {
    id
    suffix
    prefix
    firstName
    middleName
    lastName
    updatedAt
    notes
    source
    thumbnailId
    starred
    phoneNumbers {
      value
      type
      label
      normalizedNumber
    }
    addresses {
      value
      type
      label
    }
    emails {
      value
      type
      label
    }
    websites {
      value
      type
      label
    }
    events {
      value
      type
      label
    }
    ims {
      value
      protocol
      customProtocol
    }
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,M=`
  fragment CallFragment on Call {
    id
    name
    number
    durationSec
    accountId
    startedAt
    photo
    type
    geo {
      country
      numberType
      carrier
      description
    }
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,N=`
  fragment FileFragment on File {
    isSystem
    path
    isDir
    createdAt
    updatedAt
    size
    childCount
    mediaId
  }
`,P=`
  fragment ImageFragment on Image {
    id
    title
    path
    size
    bucketId
    takenAt
    createdAt
    updatedAt
    thumbHash
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,F=`
  fragment VideoFragment on Video {
    id
    title
    path
    durationMs
    size
    bucketId
    createdAt
    updatedAt
    takenAt
    thumbHash
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,re=`
  fragment AudioFragment on Audio {
    id
    title
    artist
    path
    durationMs
    size
    bucketId
    albumFileId
    createdAt
    updatedAt
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,I=`
  fragment NoteFragment on Note {
    id
    title
    content
    deletedAt
    createdAt
    updatedAt
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,ie=`
  fragment DocFragment on Doc {
    id
    title
    path
    extension
    size
    bucketId
    createdAt
    updatedAt
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,L=`
  fragment FeedFragment on Feed {
    id
    name
    url
    logo
    fetchContent
    createdAt
    updatedAt
  }
`,R=`
  fragment FeedEntryFragment on FeedEntry {
    id
    title
    url
    image
    author
    description
    content
    feedId
    publishedAt
    createdAt
    updatedAt
    tags {
      ...TagSubFragment
    }
  }
  ${E}
`,ae=`
  fragment PackageFragment on Package {
    id
    name
    type
    version
    path
    size
    certs {
      issuer
      subject
      serialNumber
      validFrom
      validTo
    }
    installedAt
    updatedAt
  }
`,oe=`
  fragment NotificationFragment on Notification {
    id
    onlyOnce
    isClearable
    appId
    appName
    postedAt
    silent
    title
    body
    actions
    replyActions
  }
`,z=`
  fragment ClipboardItemFragment on ClipboardItem {
    id
    text
    source
    label
    sensitive
    createdAt
  }
`,B=`
  fragment DeviceInfoFragment on DeviceInfo {
    name
    platform
    manufacturer
    model
    osName
    osVersion
    kernelVersion
    appVersion
    appBuildNumber
    language
    cpuArch
    cpuModel
    totalMemory
    totalStorage
    display {
      width
      height
      density
    }
    android {
      sdkVersion
      versionCodeName
      securityPatch
      bootloader
      fingerprint
      hardware
      radioVersion
      board
      buildBrand
      buildNumber
      device
      javaVmVersion
      glEsVersion
      buildTime
    }
  }
`,V=`
  fragment DeviceStatusFragment on DeviceStatus {
    uptimeSec
    batteryLevel
    charging
    temperatures {
      label
      celsius
    }
    cpuUsage
    memoryAvailable
    storageAvailable
  }
`,H=`
  fragment BookmarkFragment on Bookmark {
    id
    url
    title
    faviconPath
    groupId
    pinned
    clickCount
    lastClickedAt
    sortOrder
    createdAt
    updatedAt
  }
`,U=`
  fragment BookmarkGroupFragment on BookmarkGroup {
    id
    name
    collapsed
    sortOrder
    itemCount
    createdAt
    updatedAt
  }
`,W=`
  fragment ChatChannelFragment on ChatChannel {
    actions { isOwner canRename canManageMembers canLeave canDelete }
    id
    name
    ownerId
    members {
      ...ChatChannelMemberFragment
    }
    version
    status
    createdAt
    updatedAt
  }

  fragment ChatChannelMemberFragment on ChatChannelMember {
    peerId
    status
  }

`,G=function(e){return e.InvalidSubscription=`INVALID_SUBSCRIPTION`,e.SubscriptionResultTooLarge=`SUBSCRIPTION_RESULT_TOO_LARGE`,e.ResyncRequired=`RESYNC_REQUIRED`,e.SlowClient=`SLOW_CLIENT`,e}({}),K=new Set(Object.values(G));function q(e){return typeof e==`string`&&K.has(e)?e:void 0}function J(e,t){return se(e,t)}function se(e,t){let n=g(`/graphql`,t),r=new URL(n,p()),a=l(),s=d();if(!s)throw Error(`Subscription session missing`);r.searchParams.set(`cid`,a);let c=h(r.toString(),u());c.binaryType=`arraybuffer`;let f=!0,m=!1,_,v,y,b=setTimeout(()=>S(Error(`Subscription handshake timeout`)),1e4),x={send(e){try{if(!f||!m||!_)throw Error(`Subscription connection unavailable`);n!==`/graphql`&&ce(e)&&(e={...e,payload:{...e.payload,query:o(e.payload.query)}}),c.send(_.encode(new TextEncoder().encode(JSON.stringify(e))))}catch(e){S(e)}},close(){f=!1,_=void 0,clearTimeout(b),clearTimeout(y),clearInterval(v),c.close()}};function S(t){f&&(x.close(),e.dropped(t))}return c.onopen=()=>{if(f)try{_=new ee(a,i(s)),c.send(_.registration)}catch(e){S(e)}},c.onmessage=t=>{if(f)try{if(!_||!(t.data instanceof ArrayBuffer))throw Error(`Encrypted subscription frame required`);if(m){let n=JSON.parse(new TextDecoder().decode(_.decode(new Uint8Array(t.data))));typeof n==`object`&&n&&`type`in n&&n.type===`pong`?clearTimeout(y):e.message(n)}else{if(_.acknowledge(new Uint8Array(t.data)),c.send(_.encode(new Uint8Array)),m=!0,clearTimeout(b),!f||(e.opened(),!f))return;v=setInterval(()=>{x.send({type:`ping`}),f&&(y=setTimeout(()=>S(Error(`Subscription heartbeat timeout`)),1e4))},2e4)}}catch(e){S(e)}},c.onerror=()=>S(Error(`Subscription connection error`)),c.onclose=()=>S(Error(`Subscription connection closed`)),x}function ce(e){if(!e||typeof e!=`object`||!(`type`in e)||e.type!==`subscribe`||!(`payload`in e))return!1;let t=e.payload;return!!t&&typeof t==`object`&&`query`in t&&typeof t.query==`string`}function le(i,a={kind:`LOCAL`}){if(a.kind===`PEER`&&!a.peerId)throw Error(n.NativePeerIdMissing);let o=!0,s,c=Promise.resolve(),l={send(e){if(!o||s===void 0)throw Error(`Native subscription unavailable`);let n=s;c=c.then(()=>o?t(`native_subscription_send`,{handle:n,message:JSON.stringify(e)}):void 0).catch(d)},close(){u(),o=!1,s!==void 0&&t(`native_subscription_close`,{handle:s}).catch(console.error),s=void 0}},u=e(l.close);function d(e){o&&(l.close(),i.dropped(e))}return(async()=>{let e=await r();if(!o)return;let n=await t(`native_subscription_open`,{scope:e,target:a});if(!o){await t(`native_subscription_close`,{handle:n});return}for(s=n,i.opened();o;){let e=await t(`native_subscription_read`,{handle:n});o&&i.message(JSON.parse(e))}})().catch(d),l}var Y=class{openConnection;retryConnection;constructor(e=J,t=()=>!m()){this.openConnection=e,this.retryConnection=t}connection;operations=new Map;ids=new Map;sequence=0;pending=new Set;readyIds=new Set;fieldReady=new Map;attaching=!1;acknowledged=!1;active=!1;retry;failures=0;generation=0;consumers=new Map;available=[];attachments=new Set;connectionListeners=new Set;onConnectionChange(e){return this.connectionListeners.add(e),()=>{this.connectionListeners.delete(e)}}subscribe(e,t){let n=this.consumers.get(e)??new Set;this.consumers.set(e,n);let r=e=>t(e);return n.add(r),this.updateOperations(),()=>{n.delete(r)&&(n.size||this.consumers.delete(e),this.updateOperations())}}waitForField(e,t){return[...this.ids].some(([t,n])=>n===e&&this.readyIds.has(t))?Promise.resolve(!0):new Promise(n=>{let r=this.fieldReady.get(e)??new Set;this.fieldReady.set(e,r);let i=t=>{clearTimeout(a),r.delete(o),r.size||this.fieldReady.delete(e),n(t)},a=setTimeout(()=>i(!1),t),o=()=>i(!0);r.add(o)})}onAttached(e){let t=()=>e();return this.attachments.add(t),()=>{this.attachments.delete(t)}}ready(){for(let e of[...this.attachments])if(this.attachments.has(e))try{e()}catch(e){console.error(`GraphQL subscription snapshot failed`,e)}}deliver(e,t){let n=this.consumers.get(e.field);if(n){for(let r of[...n])if(n.has(r))try{let n=r(t);n&&n.catch(t=>console.error(`GraphQL subscription consumer failed`,e.field,t))}catch(t){console.error(`GraphQL subscription consumer failed`,e.field,t)}}}start(){this.active=!0,this.connect()}setOperations(e){this.available=e,this.updateOperations()}updateOperations(){let e=new Map(this.available.filter(e=>this.consumers.has(e.field)).map(e=>[e.field,e]));for(let t of this.operations.keys())if(!e.has(t))for(let[e,n]of this.ids)n===t&&(this.acknowledged&&this.connection?.send({id:e,type:`complete`}),this.ids.delete(e),this.readyIds.delete(e),this.pending.delete(e));for(let[t,n]of e)!this.operations.has(t)&&this.acknowledged&&this.send(n);this.operations=e}send(e){let t=`${this.generation}:${++this.sequence}`;this.ids.set(t,e.field),this.pending.add(t),this.connection?.send({type:`subscribe`,id:t,payload:{query:e.document}})}connect(){if(!this.active)return;this.attaching=!0;let e=++this.generation;try{this.connection=this.openConnection({opened:()=>{if(e===this.generation){this.acknowledged=!0;for(let e of this.connectionListeners)e(!0);this.failures=0,this.pending.clear(),this.ids.clear(),this.readyIds.clear();for(let e of this.operations.values())this.send(e)}},message:t=>{e===this.generation&&this.receive(t)},dropped:t=>{e===this.generation&&this.dropped(t)}})}catch(e){this.dropped(e)}}receive(e){if(!e||typeof e!=`object`||!(`type`in e)||!(`id`in e)||typeof e.id!=`string`)throw Error(`Invalid subscription message`);let t=e,n=this.operations.get(this.ids.get(t.id)??``);if(n)if(t.type===`next`){if(!t.payload||Array.isArray(t.payload))throw Error(`Invalid subscription result`);if(t.payload.extensions?.subscriptionReady){!this.attaching&&!this.pending.size&&(this.attaching=!0,this.pending=new Set(this.ids.keys())),this.readyIds.add(t.id);for(let e of this.fieldReady.get(n.field)??[])e();this.settled(t.id)}t.payload.errors?.length&&console.error(`GraphQL subscription errors`,n.field,t.payload.errors),t.payload.data&&Object.hasOwn(t.payload.data,n.field)&&this.deliver(n,t.payload.data[n.field])}else if(t.type===`error`){if(this.readyIds.delete(t.id),!Array.isArray(t.payload))throw Error(`Invalid subscription error`);if(console.error(`GraphQL subscription failed`,n.field,t.payload),t.payload.some(e=>q(e.extensions?.code)===G.ResyncRequired)){this.ids.delete(t.id),this.pending.delete(t.id),this.attaching=!0,this.send(n);return}this.ids.delete(t.id),this.settled(t.id)}else if(t.type===`complete`)this.readyIds.delete(t.id),this.ids.delete(t.id),this.settled(t.id);else throw Error(`Unknown subscription message`)}settled(e){this.pending.delete(e)&&this.pending.size===0&&this.attaching&&(this.attaching=!1,this.ready())}dropped(e){console.error(e),this.generation++,this.connection?.close(),this.acknowledged=!1;for(let e of this.connectionListeners)e(!1);this.connection=void 0,this.pending.clear(),this.ids.clear(),this.readyIds.clear(),this.active&&this.retryConnection()&&(this.retry=setTimeout(()=>this.connect(),Math.min(5e3,++this.failures*1e3)))}stop(){this.active=!1,this.attaching=!1;for(let e of this.connectionListeners)e(null);this.generation++,clearTimeout(this.retry),this.acknowledged=!1,this.connection?.close(),this.connection=void 0,this.pending.clear(),this.ids.clear(),this.readyIds.clear()}},X=new Y,ue={audios:`audioCount(query: $mediaQuery)`,images:`imageCount(query: $mediaQuery)`,videos:`videoCount(query: $mediaQuery)`,docs:`docCount(query: "")`,packages:`packageCount(query: "")`,notes:`noteCount(query: "")`,feedEntries:`feedEntryCount(query: "")`,messages:`smsCount(query: "")`,calls:`callCount(query: "")`,contacts:`contactCount(query: "")`};function de(e=[]){let t=e.map(e=>ue[e]).join(`
    `);return`
  query homeStats${t.includes(`$mediaQuery`)?`($mediaQuery: String!)`:``} {
    ${t}
    mounts {
      ...MountFragment
    }
  }
  ${w}
`}function Z(e){return e instanceof f?e.status===403?c.RemoteAccessDisabled:e.message:a.NetworkError}function Q(e){if(e)return typeof e==`function`?e():e}function fe(e){let t=_(!1),n=_(),r=0;async function i(i,a=!1){if(e.enabled&&!e.enabled())return;let o=r;t.value=!0;try{let t=i??Q(e.variables),c=await s(typeof e.document==`function`?e.document():e.document,t,{fresh:a});if(o!==r)return;c.errors?.length?e.handle(c.data,c.errors[0].message):(n.value=c.data,e.handle(c.data,``))}catch(t){if(o!==r||t instanceof f&&t.canceled)return;e.handle(void 0,Z(t))}finally{o===r&&(t.value=!1)}}i();let a=!0,o=C();return o&&(y(()=>{a=!1}),x(()=>{a=!0})),typeof e.variables==`function`&&S(e.variables,async()=>{await v(),a&&i()},{deep:!0}),typeof e.document==`function`&&S(e.document,async()=>{await v(),a&&i()}),e.enabled&&S(e.enabled,async(e,t)=>{await v(),a&&e&&!t&&i()}),o&&b(X.onAttached(()=>{a&&(r++,i(void 0,!0))})),{loading:t,result:n,refetch:i}}function pe(e){let t=_(!1),n=_(),r=0,i=0,a=0,o,c=0,l=!0,u;function d(){c++,a=0,o=void 0,t.value=!1}if(C()){x(()=>{l=!0}),y(()=>{l=!1,d()});let e=X.onAttached(()=>{l&&u&&p(u.variables,{...u.options,latest:!0,force:!0})});b(()=>{d(),e()})}async function p(l,p={}){p.force&&d();let m=c;u={variables:l,options:p};let h=++r,g=p.latest?++i:void 0,_=l??Q(e.variables),v=_?{..._}:void 0,y={variables:v,requestId:h,meta:p.meta};p.latest?o=h:a++,t.value=!0;try{let t=typeof e.document==`function`?e.document():e.document,r=p.force?await s(t,v,{fresh:!0}):await s(t,v);if(m!==c||p.latest&&g!==i)return;r.errors?.length?e.handle(r.data,r.errors[0].message,y):(n.value=r.data,e.handle(r.data,``,y))}catch(t){if(m!==c||t instanceof f&&t.canceled)return;(!p.latest||g===i)&&e.handle(void 0,Z(t),y)}finally{m===c&&(p.latest?o===h&&(o=void 0):a--,t.value=a>0||o!==void 0)}}return{loading:t,result:n,fetch:p}}var me=`
  query ($query: String!) {
    chatItems(query: $query, offset: 0, limit: 200, sortBy: NEWEST_FIRST) {
      ...ChatItemFragment
    }
  }
  ${D}
`;`${D}`;var he=`
  query {
    peers {
      id
      name
      ip
      status
      online
      managed
      port
      deviceType
      createdAt
      updatedAt
    }
  }
`,ge=`
  query {
    chatConversations {
      id
      chat { ...ChatItemFragment }
    }
  }
  ${D}
`,_e=`
  query appFiles($offset: Int!, $limit: Int!) {
    appFiles(query: "", offset: $offset, limit: $limit) {
      id
      size
      mimeType
      fileName
      createdAt
      updatedAt
    }
    appFileCount(query: "")
  }
`,ve=`
  query ($type: DataType!, $keys: [String!]!) {
    tagRelations(type: $type, keys: $keys) {
      tagId
      key
    }
  }
`,ye=`
  query {
    chatChannels {
      ...ChatChannelFragment
    }
  }
${W}
`,be=`
  query ($path: String!) {
    fileInfo(path: $path) {
      ... on FileInfo {
        path
        updatedAt
        size
      }
      data {
        ... on ImageFileInfo {
          width
          height
          location {
            latitude
            longitude
          }
        }
        ... on VideoFileInfo {
          durationMs
          width
          height
          location {
            latitude
            longitude
          }
        }
        ... on AudioFileInfo {
          durationMs
          location {
            latitude
            longitude
          }
        }
      }
    }
  }
`,xe=`
  query sms($offset: Int!, $limit: Int!, $query: String!) {
    sms(query: $query, offset: $offset, limit: $limit) {
      ...SmsFragment
    }
    smsCount(query: $query)
  }
  ${O}
`,Se=`
  query {
    sims {
      id
      label
      number
      subscriptionId
    }
  }
`,Ce=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationFragment
    }
    smsConversationCount(query: $query)
  }
  ${k}
`,we=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationWithAddressesFragment
    }
    smsConversationCount(query: $query)
  }
  ${A}
`,Te=`
  query contacts($offset: Int!, $limit: Int!, $query: String!) {
    contacts(query: $query, offset: $offset, limit: $limit) {
      ...ContactFragment
    }
    contactCount(query: $query)
  }
  ${j}
`,Ee=`
  query {
    contactSources {
      name
      type
    }
  }
`,De=`
  query calls($offset: Int!, $limit: Int!, $query: String!) {
    calls(query: $query, offset: $offset, limit: $limit) {
      ...CallFragment
    }
    callCount(query: $query)
  }
  ${M}
`,Oe=`
  query images($offset: Int!, $limit: Int!, $query: String!, $sortBy: ImageSortBy!) {
    images(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...ImageFragment
    }
    imageCount(query: $query)
  }
  ${P}
`,ke=`
  query {
    imageSearchStatus {
      status
      downloadProgress
      errorMessage
      modelSize
      modelDir
      isIndexing
      totalImages
      indexedImages
    }
  }
`,Ae=`
  query($volumeId: ID) {
    fileIndexScanProgress(volumeId: $volumeId) { volumeId
      indexed
      pending
      total
      state
      error
    }
  }
`,je=`
  query videos($offset: Int!, $limit: Int!, $query: String!, $sortBy: VideoSortBy!) {
    videos(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...VideoFragment
    }
    videoCount(query: $query)
  }
  ${F}
`,Me=`
  query audios($offset: Int!, $limit: Int!, $query: String!, $sortBy: AudioSortBy!) {
    items: audios(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...AudioFragment
    }
    total: audioCount(query: $query)
  }
  ${re}
`,Ne=`
  query files($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...FileFragment
    }
  }
  ${N}
`,Pe=`
  query directoryEntries($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      path
      isDir
      isSystem
    }
  }
`,Fe=`
  query recentFiles {
    recentFiles {
      ...FileFragment
    }
  }
  ${N}
`,Ie=`
  query {
    mounts {
      ...MountFragment
    }
  }
  ${w}
`,Le=`
  query {
    disks {
      id
      name
      path
      sizeBytes
      removable
      model
    }
  }
`,Re=`
  query {
    favoriteFolders {
      rootPath
      fullPath
      alias
    }
  }
`,ze=`
  query {
    app {
      ...AppFragment
    }
  }
  ${ne}
`,Be=`
  query mediaPlayHistory($query: String!, $offset: Int!, $limit: Int!) {
    mediaPlayHistory(query: $query, offset: $offset, limit: $limit) {
      positionMs
    }
  }
`,Ve=`
  query audioQueue($offset: Int!, $limit: Int!) {
    items: audioQueueItems(query: "", offset: $offset, limit: $limit) {
      ...AudioItemFragment
    }
    total: audioQueueItemCount(query: "")
    playback: audioPlayback {
      mediaId
      path
    }
    prefs(keys: ["audio_play_mode"])
  }
  ${te}
`,He=`
  query tags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
  }
  ${T}
`,Ue=`
  query mediaBuckets($type: MediaDataType!) {
    mediaBuckets(type: $type) {
      id
      name
      itemCount
      coverItems { path updatedAt thumbHash }
    }
  }
`,We=`
  query notes($offset: Int!, $limit: Int!, $query: String!) {
    notes(query: $query, offset: $offset, limit: $limit) {
      id
      title
      deletedAt
      createdAt
      updatedAt
      tags {
        ...TagSubFragment
      }
    }
    noteCount(query: $query)
  }
  ${E}
`,Ge=`
  query note($id: ID!) {
    note(id: $id) {
      ...NoteFragment
    }
  }
  ${I}
`,Ke=`
  query {
    feeds {
      ...FeedFragment
    }
  }
  ${L}
`,qe=`
  query feedEntries($offset: Int!, $limit: Int!, $query: String!) {
    items: feedEntries(query: $query, offset: $offset, limit: $limit) {
      id
      title
      url
      image
      author
      feedId
      publishedAt
      createdAt
      updatedAt
      tags {
        ...TagSubFragment
      }
    }
    total: feedEntryCount(query: $query)
  }
  ${E}
`,Je=`
  query feedsTags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
    feeds {
      ...FeedFragment
    }
  }
  ${L}
  ${T}
`,Ye=`
  query bucketsTags($type: MediaDataType!, $tagType: DataType!) {
    tags(type: $tagType) {
      ...TagFragment
    }
    mediaBuckets(type: $type) {
      id
      name
      itemCount
      coverItems { path updatedAt thumbHash }
    }
  }
  ${T}
`,Xe=`
  query feedEntry($id: ID!) {
    feedEntry(id: $id) {
      ...FeedEntryFragment
      feed {
        ...FeedFragment
      }
    }
  }
  ${L}
  ${R}
`,Ze=`
  query imageCount($query: String!) {
    total: imageCount(query: $query)
    trash: imageCount(query: "trash:true")
  }
`,Qe=`
  query audioCount($query: String!) {
    total: audioCount(query: $query)
    trash: audioCount(query: "trash:true")
  }
`,$e=`
  query docs($offset: Int!, $limit: Int!, $query: String!, $sortBy: DocSortBy!) {
    items: docs(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...DocFragment
    }
    total: docCount(query: $query)
  }
  ${ie}
`,et=`
  query docCount($query: String!) {
    total: docCount(query: $query)
    trash: docCount(query: "trash:true")
    extGroups: docExtGroups {
      ext
      count
    }
  }
`,tt=`
  query videoCount($query: String!) {
    total: videoCount(query: $query)
    trash: videoCount(query: "trash:true")
  }
`,nt=`
  query {
    total: packageCount(query: "")
    system: packageCount(query: "type:SYSTEM")
  }
`,rt=`
  query {
    total: feedEntryCount(query: "")
    today: feedEntryCount(query: "today:true")
    feedEntryCounts {
      feedId
      count
    }
  }
`,it=`
  query {
    total: contactCount(query: "")
  }
`,at=`
  query {
    total: callCount(query: "")
    incoming: callCount(query: "type:INCOMING")
    outgoing: callCount(query: "type:OUTGOING")
    missed: callCount(query: "type:MISSED")
  }
`,ot=`
  query {
    smsBoxCounts {
      total
      inbox
      sent
      drafts
    }
  }
`,st=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationFragment
    }
  }
  ${k}
`,ct=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationWithAddressesFragment
    }
  }
  ${A}
`,lt=`
  query {
    total: noteCount(query: "")
    trash: noteCount(query: "trash:true")
  }
`,ut=`
  query packages($offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    packages(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...PackageFragment
    }
    packageCount(query: $query)
  }
  ${ae}
`,dt=`
  query packageStatuses($ids: [ID!]!) {
    packageStatuses(ids: $ids) {
      id
      exists
      updatedAt
    }
  }
`,ft=`
  query {
    isScreenMirroring
    screenMirrorControlEnabled
    screenMirrorQuality {
      mode
      resolution
    }
  }
`,pt=`
  query {
    screenMirrorVideoCodec {
      annexB
      keyFrame
    }
  }
`,mt=`
  query {
    screenMirrorControlEnabled
  }
`,ht=`
  mutation {
    requestScreenMirrorKeyFrame
  }
`,gt=`
  query {
    notifications(query: "", offset: 0, limit: 200) {
      ...NotificationFragment
    }
  }
  ${oe}
`,_t=`
  query clipboardItems($offset: Int!, $limit: Int!, $query: String!) {
    clipboardItems(query: $query, offset: $offset, limit: $limit) {
      ...ClipboardItemFragment
    }
    clipboardItemCount(query: $query)
  }
  ${z}
`,vt=`
  query {
    deviceInfo {
      ...DeviceInfoFragment
    }
    deviceStatus {
      ...DeviceStatusFragment
    }
  }
  ${B}
  ${V}
`,yt=`
  query {
    deviceStatus {
      batteryLevel
      charging
    }
  }
`,bt=`
  query AppLogs($offset: Int!, $limit: Int!) {
    appLogs(query: "", offset: $offset, limit: $limit)
  }
`,xt=`
  query {
    appLogPath
  }
`,St=`
  query {
    dbPath
  }
`,Ct=`
  query uploadedChunks($fileId: String!) {
    uploadedChunks(fileId: $fileId) { index sizeBytes }
  }
`,wt=`
  query mergeStatus($fileId: String!) {
    mergeStatus(fileId: $fileId) {
      status
      value
      mergedSize
      error
    }
  }
`,Tt=`
  query {
    pomodoroToday {
      date
      completedCount
      currentRound
      timeLeftSec
      totalTimeSec
      isRunning
      isPaused
      state
    }
    pomodoroSettings {
      workDurationMin
      shortBreakDurationMin
      longBreakDurationMin
      pomodorosBeforeLongBreak
      showNotification
      playSoundOnComplete
    }
  }
`,Et=`
  query {
    prefs
  }
`,$=`
  query {
    dbTables {
      name
      createSql
      columns {
        name
        dataType
        notNull
        defaultValue
        primaryKey
      }
    }
  }
`,Dt=`
  query DbTableRowCount($table: String!) {
    dbTableRowCount(table: $table)
  }
`,Ot=`
  query DbTableRows($table: String!, $offset: Int!, $limit: Int!) {
    dbTableRows(table: $table, offset: $offset, limit: $limit)
  }
`,kt=`
  query {
    bookmarks {
      ...BookmarkFragment
    }
    bookmarkGroups {
      ...BookmarkGroupFragment
    }
  }
  ${H}
  ${U}
`,At=`
  query appUpdate {
    appUpdate { currentVersion latestVersion hasUpdate url releaseName publishedAt }
  }
`,jt=`
  query NearbyDevices {
    nearbyDevices { signaturePublicKey id name ips bestIp port deviceType version platform lastSeen status discoveryMethods remoteAccess }
    isDiscovering
  }
`,Mt=`
  query indexedFiles($query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    files: indexedFiles(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) { ...FileFragment }
    count: indexedFileCount(query: $query)
  }
  ${N}
`,Nt=`
  subscription fileSearchResults($root: String!, $query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    fileSearchResults(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      items { ...FileFragment }
      count
      offset
      complete
    }
  }
  ${N}
`,Pt=`
  query exportFeeds {
    exportFeeds
  }
`,Ft=`
  query exportNotes($query: String!) {
    exportNotes(query: $query)
  }
`,It=`
  query trashedFiles($offset: Int!, $limit: Int!) {
    trashedFiles(query: "", offset: $offset, limit: $limit) {
      name path size updatedAt isDir childCount
    }
  }
`;export{wt as $,et as A,le as At,Ae as B,I as Bt,Dt as C,It as Ct,yt as D,de as Dt,vt as E,je as Et,qe as F,D as Ft,ke as G,Nt as H,rt as I,j as It,pe as J,Oe as K,Xe as L,R as Lt,Pt as M,H as Mt,Ft as N,U as Nt,Pe as O,Y as Ot,Re as P,W as Pt,Be as Q,Ke as R,L as Rt,St as S,He as St,$ as T,tt as Tt,Ne as U,be as V,T as Vt,Ze as W,ft as X,fe as Y,Ue as Z,me as _,Ce as _t,At as a,gt as at,Ee as b,xe as bt,Qe as c,ut as ct,kt as d,Et as dt,Ie as et,Ye as f,Fe as ft,ge as g,Se as gt,ye as h,pt as ht,bt as i,We as it,$e as j,J as jt,Le as k,X as kt,Ve as l,he as lt,De as m,mt,ze as n,lt as nt,st as o,nt as ot,at as p,ht as pt,Mt as q,xt as r,Ge as rt,ct as s,dt as st,_e as t,jt as tt,Me as u,Tt as ut,_t as v,we as vt,Ot as w,Ct as wt,Te as x,ve as xt,it as y,ot as yt,Je as z,N as zt};