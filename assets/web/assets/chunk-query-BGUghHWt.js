import{r as e,t}from"./chunk-native-invoke-DYRnWgQ8.js";import{a as n,r}from"./index-CZgryEBO.js";import{C as i,K as a,c as o,i as s,q as c}from"./chunk-gql-client-DBgg5wOG.js";import{a as l,o as u}from"./chunk-client-id-JJHYexBT.js";import{W as d,ct as f,d as p,lt as m,n as h,z as g}from"./chunk-http-B2h_Md5H.js";import{_}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{A as v,F as y,L as b,j as x,tt as S,x as C}from"./chunk-_plugin-vue_export-helper-VlZWXiHw.js";import{t as w}from"./chunk-websocket-crypto-DKjx7s9Q.js";var ee=`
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
    displayName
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
`,D=`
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
`,O=`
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
`,ne=`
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
`,re=`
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
`,ie=`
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
`,F=`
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
`,ae=`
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
`,I=`
  fragment FeedFragment on Feed {
    id
    name
    url
    logo
    fetchContent
    createdAt
    updatedAt
  }
`,L=`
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
`,oe=`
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
`,R=`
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

`,G=function(e){return e.InvalidSubscription=`INVALID_SUBSCRIPTION`,e.SubscriptionResultTooLarge=`SUBSCRIPTION_RESULT_TOO_LARGE`,e.ResyncRequired=`RESYNC_REQUIRED`,e.SlowClient=`SLOW_CLIENT`,e}({}),K=new Set(Object.values(G));function q(e){return typeof e==`string`&&K.has(e)?e:void 0}function J(e,t){return se(e,t)}function se(e,t){let n=g(`/graphql`,t),r=new URL(n,p()),a=l(),s=d();if(!s)throw Error(`Subscription session missing`);r.searchParams.set(`cid`,a);let c=h(r.toString(),u());c.binaryType=`arraybuffer`;let f=!0,m=!1,_,v,y,b=setTimeout(()=>S(Error(`Subscription handshake timeout`)),1e4),x={send(e){try{if(!f||!m||!_)throw Error(`Subscription connection unavailable`);n!==`/graphql`&&ce(e)&&(e={...e,payload:{...e.payload,query:o(e.payload.query)}}),c.send(_.encode(new TextEncoder().encode(JSON.stringify(e))))}catch(e){S(e)}},close(){f=!1,_=void 0,clearTimeout(b),clearTimeout(y),clearInterval(v),c.close()}};function S(t){f&&(x.close(),e.dropped(t))}return c.onopen=()=>{if(f)try{_=new w(a,i(s)),c.send(_.registration)}catch(e){S(e)}},c.onmessage=t=>{if(f)try{if(!_||!(t.data instanceof ArrayBuffer))throw Error(`Encrypted subscription frame required`);if(m){let n=JSON.parse(new TextDecoder().decode(_.decode(new Uint8Array(t.data))));typeof n==`object`&&n&&`type`in n&&n.type===`pong`?clearTimeout(y):e.message(n)}else{if(_.acknowledge(new Uint8Array(t.data)),c.send(_.encode(new Uint8Array)),m=!0,clearTimeout(b),!f||(e.opened(),!f))return;v=setInterval(()=>{x.send({type:`ping`}),f&&(y=setTimeout(()=>S(Error(`Subscription heartbeat timeout`)),1e4))},2e4)}}catch(e){S(e)}},c.onerror=()=>S(Error(`Subscription connection error`)),c.onclose=()=>S(Error(`Subscription connection closed`)),x}function ce(e){if(!e||typeof e!=`object`||!(`type`in e)||e.type!==`subscribe`||!(`payload`in e))return!1;let t=e.payload;return!!t&&typeof t==`object`&&`query`in t&&typeof t.query==`string`}function le(i,a={kind:`LOCAL`}){if(a.kind===`PEER`&&!a.peerId)throw Error(n.NativePeerIdMissing);let o=!0,s,c=Promise.resolve(),l={send(e){if(!o||s===void 0)throw Error(`Native subscription unavailable`);let n=s;c=c.then(()=>o?t(`native_subscription_send`,{handle:n,message:JSON.stringify(e)}):void 0).catch(d)},close(){u(),o=!1,s!==void 0&&t(`native_subscription_close`,{handle:s}).catch(console.error),s=void 0}},u=e(l.close);function d(e){o&&(l.close(),i.dropped(e))}return(async()=>{let e=await r();if(!o)return;let n=await t(`native_subscription_open`,{scope:e,target:a});if(!o){await t(`native_subscription_close`,{handle:n});return}for(s=n,i.opened();o;){let e=await t(`native_subscription_read`,{handle:n});o&&i.message(JSON.parse(e))}})().catch(d),l}var Y=class{openConnection;retryConnection;constructor(e=J,t=()=>!m()){this.openConnection=e,this.retryConnection=t}connection;operations=new Map;ids=new Map;sequence=0;pending=new Set;attaching=!1;acknowledged=!1;active=!1;retry;failures=0;generation=0;consumers=new Map;available=[];attachments=new Set;connectionListeners=new Set;onConnectionChange(e){return this.connectionListeners.add(e),()=>{this.connectionListeners.delete(e)}}subscribe(e,t,n){let r=this.consumers.get(e)??new Set;this.consumers.set(e,r);let i={next:e=>t(e),onEnd:n};return r.add(i),this.updateOperations(),()=>{r.delete(i)&&(r.size||this.consumers.delete(e),this.updateOperations())}}canReceive(e){return!this.active||!this.operations.has(e)?!1:this.acknowledged?[...this.ids.values()].includes(e):this.connection!==void 0||this.retry!==void 0}onAttached(e){let t=()=>e();return this.attachments.add(t),()=>{this.attachments.delete(t)}}ready(){for(let e of[...this.attachments])if(this.attachments.has(e))try{e()}catch(e){console.error(`GraphQL subscription snapshot failed`,e)}}deliver(e,t){let n=this.consumers.get(e.field);if(n){for(let r of[...n])if(n.has(r))try{let n=r.next(t);n&&n.catch(t=>console.error(`GraphQL subscription consumer failed`,e.field,t))}catch(t){console.error(`GraphQL subscription consumer failed`,e.field,t)}}}start(){this.active=!0,this.connect()}setOperations(e){this.available=e,this.updateOperations()}updateOperations(){let e=new Map(this.available.filter(e=>this.consumers.has(e.field)).map(e=>[e.field,e]));for(let t of this.operations.keys())if(!e.has(t))for(let[e,n]of this.ids)n===t&&(this.acknowledged&&this.connection?.send({id:e,type:`complete`}),this.ids.delete(e),this.pending.delete(e));for(let[t,n]of e)!this.operations.has(t)&&this.acknowledged&&this.send(n);this.operations=e}send(e){let t=`${this.generation}:${++this.sequence}`;this.ids.set(t,e.field),this.pending.add(t),this.connection?.send({type:`subscribe`,id:t,payload:{query:e.document}})}connect(){if(!this.active)return;this.retry=void 0,this.attaching=!0;let e=++this.generation;try{this.connection=this.openConnection({opened:()=>{if(e===this.generation){this.acknowledged=!0;for(let e of this.connectionListeners)e(!0);this.failures=0,this.pending.clear(),this.ids.clear();for(let e of this.operations.values())this.send(e)}},message:t=>{e===this.generation&&this.receive(t)},dropped:t=>{e===this.generation&&this.dropped(t)}})}catch(e){this.dropped(e)}}receive(e){if(!e||typeof e!=`object`||!(`type`in e)||!(`id`in e)||typeof e.id!=`string`)throw Error(`Invalid subscription message`);let t=e,n=this.operations.get(this.ids.get(t.id)??``);if(n){if(t.type===`next`){if(!t.payload||Array.isArray(t.payload))throw Error(`Invalid subscription result`);t.payload.extensions?.subscriptionReady&&(!this.attaching&&!this.pending.size&&(this.attaching=!0,this.pending=new Set(this.ids.keys())),this.settled(t.id)),t.payload.errors?.length&&console.error(`GraphQL subscription errors`,n.field,t.payload.errors),t.payload.data&&Object.hasOwn(t.payload.data,n.field)&&this.deliver(n,t.payload.data[n.field]);return}if(t.type===`error`){if(!Array.isArray(t.payload))throw Error(`Invalid subscription error`);if(console.error(`GraphQL subscription failed`,n.field,t.payload),t.payload.some(e=>q(e.extensions?.code)===G.ResyncRequired)){this.ids.delete(t.id),this.pending.delete(t.id),this.attaching=!0,this.send(n);return}}else if(t.type!==`complete`)throw Error(`Unknown subscription message`);this.ids.delete(t.id),this.settled(t.id);for(let e of this.consumers.get(n.field)??[])e.onEnd?.()}}settled(e){this.pending.delete(e)&&this.pending.size===0&&this.attaching&&(this.attaching=!1,this.ready())}dropped(e){console.error(e),this.generation++,this.connection?.close(),this.acknowledged=!1;for(let e of this.connectionListeners)e(!1);this.connection=void 0,this.pending.clear(),this.ids.clear(),this.active&&this.retryConnection()&&(this.retry=setTimeout(()=>this.connect(),Math.min(5e3,++this.failures*1e3)))}stop(){this.active=!1,this.attaching=!1;for(let e of this.connectionListeners)e(null);this.generation++,clearTimeout(this.retry),this.retry=void 0,this.acknowledged=!1,this.connection?.close(),this.connection=void 0,this.pending.clear(),this.ids.clear()}},X=new Y;function Z(e){return e instanceof f?e.status===403?c.RemoteAccessDisabled:e.message:a.NetworkError}function Q(e){if(e)return typeof e==`function`?e():e}function ue(e){let t=_(!1),n=_(),r=0;async function i(i,a=!1){if(e.enabled&&!e.enabled())return;let o=r;t.value=!0;try{let t=i??Q(e.variables),c=await s(typeof e.document==`function`?e.document():e.document,t,{fresh:a});if(o!==r)return;c.errors?.length?e.handle(c.data,c.errors[0].message):(n.value=c.data,e.handle(c.data,``))}catch(t){if(o!==r||t instanceof f&&t.canceled)return;e.handle(void 0,Z(t))}finally{o===r&&(t.value=!1)}}i();let a=!0,o=C();return o&&(y(()=>{a=!1}),x(()=>{a=!0})),typeof e.variables==`function`&&S(e.variables,async()=>{await v(),a&&i()},{deep:!0}),typeof e.document==`function`&&S(e.document,async()=>{await v(),a&&i()}),e.enabled&&S(e.enabled,async(e,t)=>{await v(),a&&e&&!t&&i()}),o&&b(X.onAttached(()=>{a&&(r++,i(void 0,!0))})),{loading:t,result:n,refetch:i}}function de(e){let t=_(!1),n=_(),r=0,i=0,a=0,o,c=0,l=!0,u;function d(){c++,a=0,o=void 0,t.value=!1}if(C()){x(()=>{l=!0}),y(()=>{l=!1,d()});let e=X.onAttached(()=>{l&&u&&p(u.variables,{...u.options,latest:!0,force:!0})});b(()=>{d(),e()})}async function p(l,p={}){p.force&&d();let m=c;u={variables:l,options:p};let h=++r,g=p.latest?++i:void 0,_=l??Q(e.variables),v=_?{..._}:void 0,y={variables:v,requestId:h,meta:p.meta};p.latest?o=h:a++,t.value=!0;try{let t=typeof e.document==`function`?e.document():e.document,r=p.force?await s(t,v,{fresh:!0}):await s(t,v);if(m!==c||p.latest&&g!==i)return;r.errors?.length?e.handle(r.data,r.errors[0].message,y):(n.value=r.data,e.handle(r.data,``,y))}catch(t){if(m!==c||t instanceof f&&t.canceled)return;(!p.latest||g===i)&&e.handle(void 0,Z(t),y)}finally{m===c&&(p.latest?o===h&&(o=void 0):a--,t.value=a>0||o!==void 0)}}return{loading:t,result:n,fetch:p}}var fe=`
  query ($query: String!) {
    chatItems(query: $query, offset: 0, limit: 200, sortBy: NEWEST_FIRST) {
      ...ChatItemFragment
    }
  }
  ${O}
`;`${O}`;var pe=`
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
`,me=`
  query {
    chatConversations {
      id
      chat { ...ChatItemFragment }
    }
  }
  ${O}
`,he=`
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
`,ge=`
  query ($type: DataType!, $keys: [String!]!) {
    tagRelations(type: $type, keys: $keys) {
      tagId
      key
    }
  }
`,_e=`
  query {
    chatChannels {
      ...ChatChannelFragment
    }
  }
${W}
`,ve=`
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
`,ye=`
  query sms($offset: Int!, $limit: Int!, $query: String!) {
    sms(query: $query, offset: $offset, limit: $limit) {
      ...SmsFragment
    }
    smsCount(query: $query)
  }
  ${ne}
`,be=`
  query {
    sims {
      id
      label
      number
      subscriptionId
    }
  }
`,xe=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationFragment
    }
    smsConversationCount(query: $query)
  }
  ${k}
`,Se=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationWithAddressesFragment
    }
    smsConversationCount(query: $query)
  }
  ${A}
`,Ce=`
  query contacts($offset: Int!, $limit: Int!, $query: String!) {
    contacts(query: $query, offset: $offset, limit: $limit) {
      ...ContactFragment
    }
    contactCount(query: $query)
  }
  ${j}
`,we=`
  query {
    contactSources {
      name
      type
    }
  }
`,Te=`
  query calls($offset: Int!, $limit: Int!, $query: String!) {
    calls(query: $query, offset: $offset, limit: $limit) {
      ...CallFragment
    }
    callCount(query: $query)
  }
  ${M}
`,Ee=`
  query images($offset: Int!, $limit: Int!, $query: String!, $sortBy: ImageSortBy!) {
    images(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...ImageFragment
    }
    imageCount(query: $query)
  }
  ${P}
`,De=`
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
`,Oe=`
  query($volumeId: ID) {
    fileIndexScanProgress(volumeId: $volumeId) { volumeId
      indexed
      pending
      total
      state
      error
    }
  }
`,ke=`
  query videos($offset: Int!, $limit: Int!, $query: String!, $sortBy: VideoSortBy!) {
    videos(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...VideoFragment
    }
    videoCount(query: $query)
  }
  ${re}
`,Ae=`
  query audios($offset: Int!, $limit: Int!, $query: String!, $sortBy: AudioSortBy!) {
    items: audios(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...AudioFragment
    }
    total: audioCount(query: $query)
  }
  ${ie}
`,je=`
  query files($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...FileFragment
    }
  }
  ${N}
`,Me=`
  query directoryEntries($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      path
      isDir
      isSystem
    }
  }
`,Ne=`
  query recentFiles {
    recentFiles {
      ...FileFragment
    }
  }
  ${N}
`,Pe=`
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
`,Fe=`
  query {
    favoriteFolders {
      rootPath
      fullPath
      alias
    }
  }
`,Ie=`
  query {
    app {
      ...AppFragment
    }
  }
  ${D}
`,Le=`
  query mediaPlayHistory($query: String!, $offset: Int!, $limit: Int!) {
    mediaPlayHistory(query: $query, offset: $offset, limit: $limit) {
      positionMs
    }
  }
`,Re=`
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
`,ze=`
  query tags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
  }
  ${T}
`,Be=`
  query mediaBuckets($type: MediaDataType!) {
    mediaBuckets(type: $type) {
      id
      name
      itemCount
      coverItems { path updatedAt thumbHash }
    }
  }
`,Ve=`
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
`,He=`
  query note($id: ID!) {
    note(id: $id) {
      ...NoteFragment
    }
  }
  ${F}
`,Ue=`
  query {
    feeds {
      ...FeedFragment
    }
  }
  ${I}
`,We=`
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
`,Ge=`
  query feedsTags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
    feeds {
      ...FeedFragment
    }
  }
  ${I}
  ${T}
`,Ke=`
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
`,qe=`
  query feedEntry($id: ID!) {
    feedEntry(id: $id) {
      ...FeedEntryFragment
      feed {
        ...FeedFragment
      }
    }
  }
  ${I}
  ${L}
`,Je=`
  query imageCount($query: String!) {
    total: imageCount(query: $query)
    trash: imageCount(query: "trash:true")
  }
`,Ye=`
  query audioCount($query: String!) {
    total: audioCount(query: $query)
    trash: audioCount(query: "trash:true")
  }
`,Xe=`
  query docs($offset: Int!, $limit: Int!, $query: String!, $sortBy: DocSortBy!) {
    items: docs(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...DocFragment
    }
    total: docCount(query: $query)
  }
  ${ae}
`,Ze=`
  query docCount($query: String!) {
    total: docCount(query: $query)
    trash: docCount(query: "trash:true")
    extGroups: docExtGroups {
      ext
      count
    }
  }
`,Qe=`
  query videoCount($query: String!) {
    total: videoCount(query: $query)
    trash: videoCount(query: "trash:true")
  }
`,$e=`
  query {
    total: packageCount(query: "")
    system: packageCount(query: "type:SYSTEM")
  }
`,et=`
  query {
    total: feedEntryCount(query: "")
    today: feedEntryCount(query: "today:true")
    feedEntryCounts {
      feedId
      count
    }
  }
`,tt=`
  query {
    total: contactCount(query: "")
  }
`,nt=`
  query {
    total: callCount(query: "")
    incoming: callCount(query: "type:INCOMING")
    outgoing: callCount(query: "type:OUTGOING")
    missed: callCount(query: "type:MISSED")
  }
`,rt=`
  query {
    smsBoxCounts {
      total
      inbox
      sent
      drafts
    }
  }
`,it=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationFragment
    }
  }
  ${k}
`,at=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationWithAddressesFragment
    }
  }
  ${A}
`,ot=`
  query {
    total: noteCount(query: "")
    trash: noteCount(query: "trash:true")
  }
`,st=`
  query packages($offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    packages(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...PackageFragment
    }
    packageCount(query: $query)
  }
  ${oe}
`,ct=`
  query packageStatuses($ids: [ID!]!) {
    packageStatuses(ids: $ids) {
      id
      exists
      updatedAt
    }
  }
`,lt=`
  query {
    isScreenMirroring
    screenMirrorControlEnabled
    screenMirrorQuality {
      mode
      resolution
    }
  }
`,ut=`
  query {
    screenMirrorVideoCodec {
      annexB
      keyFrame
    }
  }
`,dt=`
  query {
    screenMirrorControlEnabled
  }
`,ft=`
  mutation {
    requestScreenMirrorKeyFrame
  }
`,pt=`
  query {
    notifications(query: "", offset: 0, limit: 200) {
      ...NotificationFragment
    }
  }
  ${R}
`,mt=`
  query clipboardItems($offset: Int!, $limit: Int!, $query: String!) {
    clipboardItems(query: $query, offset: $offset, limit: $limit) {
      ...ClipboardItemFragment
    }
    clipboardItemCount(query: $query)
  }
  ${z}
`,ht=`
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
`,gt=`
  query {
    deviceStatus {
      batteryLevel
      charging
    }
  }
`,_t=`
  query AppLogs($offset: Int!, $limit: Int!) {
    appLogs(query: "", offset: $offset, limit: $limit)
  }
`,vt=`
  query {
    appLogPath
  }
`,yt=`
  query {
    dbPath
  }
`,$=`
  query uploadedChunks($fileId: String!) {
    uploadedChunks(fileId: $fileId) { index sizeBytes }
  }
`,bt=`
  query mergeStatus($fileId: String!) {
    mergeStatus(fileId: $fileId) {
      status
      value
      mergedSize
      error
    }
  }
`,xt=`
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
`,St=`
  query {
    prefs
  }
`,Ct=`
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
`,wt=`
  query DbTableRowCount($table: String!) {
    dbTableRowCount(table: $table)
  }
`,Tt=`
  query DbTableRows($table: String!, $offset: Int!, $limit: Int!) {
    dbTableRows(table: $table, offset: $offset, limit: $limit)
  }
`,Et=`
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
`,Dt=`
  query appUpdate {
    appUpdate { currentVersion latestVersion hasUpdate url releaseName publishedAt }
  }
`,Ot=`
  query NearbyDevices {
    nearbyDevices { signaturePublicKey id name ips bestIp port deviceType version platform lastSeen status discoveryMethods remoteAccess }
    isDiscovering
  }
`,kt=`
  query indexedFiles($query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    files: indexedFiles(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) { ...FileFragment }
    count: indexedFileCount(query: $query)
  }
  ${N}
`,At=`
  subscription fileSearchResults($root: String!, $query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    fileSearchResults(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      items { ...FileFragment }
      count
      offset
      complete
    }
  }
  ${N}
`,jt=`
  query exportFeeds {
    exportFeeds
  }
`,Mt=`
  query exportNotes($query: String!) {
    exportNotes(query: $query)
  }
`,Nt=`
  query trashedFiles($offset: Int!, $limit: Int!) {
    trashedFiles(query: "", offset: $offset, limit: $limit) {
      name path size updatedAt isDir childCount
    }
  }
`;export{bt as $,Ze as A,H as At,Oe as B,T as Bt,wt as C,$ as Ct,gt as D,X as Dt,ht as E,Y as Et,We as F,L as Ft,De as G,At as H,et as I,I as It,de as J,Ee as K,qe as L,N as Lt,jt as M,W as Mt,Mt as N,O as Nt,Me as O,le as Ot,Fe as P,j as Pt,Le as Q,Ue as R,ee as Rt,yt as S,Nt as St,Ct as T,ke as Tt,je as U,ve as V,Je as W,lt as X,ue as Y,Be as Z,fe as _,Se as _t,Dt as a,$e as at,we as b,ge as bt,Ye as c,pe as ct,Et as d,Ne as dt,Ot as et,Ke as f,ft,me as g,xe as gt,_e as h,be as ht,_t as i,pt as it,Xe as j,U as jt,Pe as k,J as kt,Re as l,xt as lt,Te as m,ut as mt,Ie as n,He as nt,it as o,ct as ot,nt as p,dt as pt,kt as q,vt as r,Ve as rt,at as s,st,he as t,ot as tt,Ae as u,St as ut,mt as v,rt as vt,Tt as w,Qe as wt,Ce as x,ze as xt,tt as y,ye as yt,Ge as z,F as zt};