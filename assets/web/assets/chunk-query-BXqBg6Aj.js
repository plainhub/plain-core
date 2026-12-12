import{et as e,i as t}from"./chunk-gql-client-CHsD7Jro.js";import{et as n}from"./chunk-http-CiqoTS7X.js";import{_ as r}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{A as i,F as a,L as o,j as s,tt as c,x as l}from"./chunk-_plugin-vue_export-helper-ClPUnndE.js";import{C as u,E as d,S as f,T as p,_ as m,a as h,b as g,c as _,d as v,f as y,g as b,h as x,i as S,l as C,m as w,n as ee,o as te,p as T,r as E,s as D,t as O,u as k,v as A,w as j,x as M,y as N}from"./chunk-fragments-QktaPh7B.js";function P(t){return t instanceof n?t.message:e.NetworkError}function F(e){if(e)return typeof e==`function`?e():e}function I(e){let o=r(!1),u=r();async function d(r,i=!1){if(!(e.enabled&&!e.enabled())){o.value=!0;try{let n=r??F(e.variables),a=await t(typeof e.document==`function`?e.document():e.document,n,{fresh:i});a.errors?.length?e.handle(a.data,a.errors[0].message):(u.value=a.data,e.handle(a.data,``))}catch(t){if(t instanceof n&&t.canceled)return;e.handle(void 0,P(t))}finally{o.value=!1}}}d();let f=!0;return l()&&(a(()=>{f=!1}),s(()=>{f=!0})),typeof e.variables==`function`&&c(e.variables,async()=>{await i(),f&&d()},{deep:!0}),typeof e.document==`function`&&c(e.document,async()=>{await i(),f&&d()}),e.enabled&&c(e.enabled,async(e,t)=>{await i(),f&&e&&!t&&d()}),{loading:o,result:u,refetch:d}}function L(e){let i=r(!1),s=r(),c=0,u=0,d=0,f,p=0;function m(){p++,d=0,f=void 0,i.value=!1}l()&&(a(m),o(m));async function h(r,a={}){a.force&&m();let o=p,l=++c,h=a.latest?++u:void 0,g=r??F(e.variables),_=g?{...g}:void 0,v={variables:_,requestId:l,meta:a.meta};a.latest?f=l:d++,i.value=!0;try{let n=typeof e.document==`function`?e.document():e.document,r=a.force?await t(n,_,{fresh:!0}):await t(n,_);if(o!==p||a.latest&&h!==u)return;r.errors?.length?e.handle(r.data,r.errors[0].message,v):(s.value=r.data,e.handle(r.data,``,v))}catch(t){if(o!==p||t instanceof n&&t.canceled)return;(!a.latest||h===u)&&e.handle(void 0,P(t),v)}finally{o===p&&(a.latest?f===l&&(f=void 0):d--,i.value=d>0||f!==void 0)}}return{loading:i,result:s,fetch:h}}var R=`
  query ($query: String!, $offset: Int! = 0, $limit: Int! = 200) {
    chatItems(query: $query, offset: $offset, limit: $limit, sortBy: NEWEST_FIRST) {
      ...ChatItemFragment
    }
  }
  ${_}
`,z=`
  query chatSearch($query: String!, $offset: Int!, $limit: Int!, $names: Boolean!) {
    chatItems(query: $query, offset: $offset, limit: $limit, sortBy: NEWEST_FIRST) {
      id fromId toId channelId createdAt
      content {
        __typename
        ... on ChatMessageContent { text items { attachment { fileName } } }
        ... on ChatShareContent { name }
      }
    }
    chatCount(query: $query)
    peers @include(if: $names) { id name }
    chatChannels @include(if: $names) { id name }
  }
`;`${_}`;var B=`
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
`,V=`
  query {
    chatConversations {
      id
      chat { ...ChatItemFragment }
    }
  }
  ${_}
`,H=`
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
`,U=`
  query ($type: DataType!, $keys: [String!]!) {
    tagRelations(type: $type, keys: $keys) {
      tagId
      key
    }
  }
`,W=`
  query {
    chatChannels {
      ...ChatChannelFragment
    }
  }
${D}
`,G=`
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
`,K=`
  query sms($offset: Int!, $limit: Int!, $query: String!) {
    sms(query: $query, offset: $offset, limit: $limit) {
      ...SmsFragment
    }
    smsCount(query: $query)
  }
  ${u}
`,q=`
  query {
    sims {
      id
      label
      number
      subscriptionId
    }
  }
`,J=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationFragment
    }
    smsConversationCount(query: $query)
  }
  ${M}
`,Y=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationWithAddressesFragment
    }
    smsConversationCount(query: $query)
  }
  ${f}
`,X=`
  query contacts($offset: Int!, $limit: Int!, $query: String!) {
    contacts(query: $query, offset: $offset, limit: $limit) {
      ...ContactFragment
    }
    contactCount(query: $query)
  }
  ${k}
`,Z=`
  query {
    contactSources {
      name
      type
    }
  }
`,Q=`
  query calls($offset: Int!, $limit: Int!, $query: String!) {
    calls(query: $query, offset: $offset, limit: $limit) {
      ...CallFragment
    }
    callCount(query: $query)
  }
  ${te}
`,ne=`
  query images($offset: Int!, $limit: Int!, $query: String!, $sortBy: ImageSortBy!) {
    images(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...ImageFragment
    }
    imageCount(query: $query)
  }
  ${m}
`,re=`
  query images($offset: Int!, $limit: Int!, $query: String!, $sortBy: ImageSortBy!) {
    images(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...ImageFragment
    }
  }
  ${m}
`,ie=`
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
`,ae=`
  query($volumeId: ID) {
    fileIndexScanProgress(volumeId: $volumeId) { volumeId
      indexed
      pending
      total
      state
      error
    }
  }
`,oe=`
  query videos($offset: Int!, $limit: Int!, $query: String!, $sortBy: VideoSortBy!) {
    videos(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...VideoFragment
    }
    videoCount(query: $query)
  }
  ${d}
`,se=`
  query audios($offset: Int!, $limit: Int!, $query: String!, $sortBy: AudioSortBy!) {
    items: audios(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...AudioFragment
    }
    total: audioCount(query: $query)
  }
  ${ee}
`,ce=`
  query files($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...FileFragment
    }
  }
  ${b}
`,le=`
  query directoryEntries($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      path
      isDir
      isSystem
    }
  }
`,ue=`
  query recentFiles {
    recentFiles {
      ...FileFragment
    }
  }
  ${b}
`,de=`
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
`,fe=`
  query {
    favoriteFolders {
      rootPath
      fullPath
      alias
    }
  }
`,pe=`
  query {
    app {
      ...AppFragment
    }
  }
  ${O}
`,me=`
  query mediaPlayHistory($query: String!, $offset: Int!, $limit: Int!) {
    mediaPlayHistory(query: $query, offset: $offset, limit: $limit) {
      positionMs
    }
  }
`,he=`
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
  ${E}
`,ge=`
  query tags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
  }
  ${j}
`,_e=`
  query mediaBuckets($type: MediaDataType!) {
    mediaBuckets(type: $type) {
      id
      name
      itemCount
      coverItems { path updatedAt thumbHash }
    }
  }
`,ve=`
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
  ${p}
`,ye=`
  query note($id: ID!) {
    note(id: $id) {
      ...NoteFragment
    }
  }
  ${A}
`,be=`
  query {
    feeds {
      ...FeedFragment
    }
  }
  ${x}
`,xe=`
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
  ${p}
`,Se=`
  query feedsTags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
    feeds {
      ...FeedFragment
    }
  }
  ${x}
  ${j}
`,Ce=`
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
  ${j}
`,we=`
  query feedEntry($id: ID!) {
    feedEntry(id: $id) {
      ...FeedEntryFragment
      feed {
        ...FeedFragment
      }
    }
  }
  ${x}
  ${w}
`,Te=`
  query imageCount($query: String!) {
    total: imageCount(query: $query)
    trash: imageCount(query: "trash:true")
  }
`,Ee=`
  query audioCount($query: String!) {
    total: audioCount(query: $query)
    trash: audioCount(query: "trash:true")
  }
`,De=`
  query docs($offset: Int!, $limit: Int!, $query: String!, $sortBy: DocSortBy!) {
    items: docs(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...DocFragment
    }
    total: docCount(query: $query)
  }
  ${T}
`,Oe=`
  query docCount($query: String!) {
    total: docCount(query: $query)
    trash: docCount(query: "trash:true")
    extGroups: docExtGroups {
      ext
      count
    }
  }
`,ke=`
  query videoCount($query: String!) {
    total: videoCount(query: $query)
    trash: videoCount(query: "trash:true")
  }
`,Ae=`
  query {
    total: packageCount(query: "")
    system: packageCount(query: "type:SYSTEM")
  }
`,je=`
  query {
    total: feedEntryCount(query: "")
    today: feedEntryCount(query: "today:true")
    feedEntryCounts {
      feedId
      count
    }
  }
`,Me=`
  query {
    total: contactCount(query: "")
  }
`,Ne=`
  query {
    total: callCount(query: "")
    incoming: callCount(query: "type:INCOMING")
    outgoing: callCount(query: "type:OUTGOING")
    missed: callCount(query: "type:MISSED")
  }
`,Pe=`
  query {
    smsBoxCounts {
      total
      inbox
      sent
      drafts
    }
  }
`,Fe=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationFragment
    }
  }
  ${M}
`,Ie=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationWithAddressesFragment
    }
  }
  ${f}
`,Le=`
  query {
    total: noteCount(query: "")
    trash: noteCount(query: "trash:true")
  }
`,Re=`
  query packages($offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    packages(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...PackageFragment
    }
    packageCount(query: $query)
  }
  ${g}
`,ze=`
  query packageStatuses($ids: [ID!]!) {
    packageStatuses(ids: $ids) {
      id
      exists
      updatedAt
    }
  }
`,Be=`
  query {
    isScreenMirroring
    screenMirrorControlEnabled
    screenMirrorQuality {
      mode
      resolution
    }
  }
`,Ve=`
  query {
    screenMirrorVideoCodec {
      annexB
      keyFrame
    }
  }
`,He=`
  query {
    screenMirrorControlEnabled
  }
`,Ue=`
  mutation {
    requestScreenMirrorKeyFrame
  }
`,We=`
  query {
    notifications(query: "", offset: 0, limit: 200) {
      ...NotificationFragment
    }
  }
  ${N}
`,Ge=`
  query clipboardItems($offset: Int!, $limit: Int!, $query: String!) {
    clipboardItems(query: $query, offset: $offset, limit: $limit) {
      ...ClipboardItemFragment
    }
    clipboardItemCount(query: $query)
  }
  ${C}
`,Ke=`
  query {
    deviceInfo {
      ...DeviceInfoFragment
    }
    deviceStatus {
      ...DeviceStatusFragment
    }
  }
  ${v}
  ${y}
`,qe=`
  query {
    deviceStatus {
      batteryLevel
      charging
    }
  }
`,Je=`
  query AppLogs($offset: Int!, $limit: Int!) {
    appLogs(query: "", offset: $offset, limit: $limit)
  }
`,$=`
  query {
    appLogPath
  }
`,Ye=`
  query {
    dbPath
  }
`,Xe=`
  query uploadedChunks($fileId: String!) {
    uploadedChunks(fileId: $fileId) { index sizeBytes }
  }
`,Ze=`
  query mergeStatus($fileId: String!) {
    mergeStatus(fileId: $fileId) {
      status
      value
      mergedSize
      error
    }
  }
`,Qe=`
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
`,$e=`
  query {
    prefs
  }
`,et=`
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
`,tt=`
  query DbTableRowCount($table: String!) {
    dbTableRowCount(table: $table)
  }
`,nt=`
  query DbTableRows($table: String!, $offset: Int!, $limit: Int!) {
    dbTableRows(table: $table, offset: $offset, limit: $limit)
  }
`,rt=`
  query {
    bookmarks {
      ...BookmarkFragment
    }
    bookmarkGroups {
      ...BookmarkGroupFragment
    }
  }
  ${S}
  ${h}
`,it=`
  query appUpdate {
    appUpdate { currentVersion latestVersion hasUpdate url releaseName publishedAt }
  }
`,at=`
  query NearbyDevices {
    nearbyDevices { signaturePublicKey id name ips bestIp port deviceType version platform lastSeen status discoveryMethods remoteAccess }
    isDiscovering
  }
`,ot=`
  query indexedFiles($query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    files: indexedFiles(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) { ...FileFragment }
    count: indexedFileCount(query: $query)
  }
  ${b}
`,st=`
  subscription fileSearchResults($root: String!, $query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    fileSearchResults(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      items { ...FileFragment }
      count
      offset
      complete
    }
  }
  ${b}
`,ct=`
  query exportFeeds {
    exportFeeds
  }
`,lt=`
  query exportNotes($query: String!) {
    exportNotes(query: $query)
  }
`,ut=`
  query trashedFiles($offset: Int!, $limit: Int!) {
    trashedFiles(query: "", offset: $offset, limit: $limit) {
      name path size updatedAt isDir childCount
    }
  }
`;export{_e as $,de as A,Se as B,Ye as C,ge as Ct,Ke as D,oe as Dt,et as E,ke as Et,fe as F,Te as G,G as H,xe as I,ne as J,re as K,je as L,De as M,ct as N,qe as O,lt as P,Be as Q,we as R,X as S,U as St,nt as T,Xe as Tt,st as U,ae as V,ce as W,L as X,ot as Y,I as Z,R as _,q as _t,it as a,ve as at,Me as b,Pe as bt,Ee as c,ze as ct,rt as d,Qe as dt,me as et,Ce as f,$e as ft,V as g,Ve as gt,W as h,He as ht,Je as i,ye as it,Oe as j,le as k,he as l,Re as lt,Q as m,Ue as mt,pe as n,at as nt,Fe as o,We as ot,Ne as p,ue as pt,ie as q,$ as r,Le as rt,Ie as s,Ae as st,H as t,Ze as tt,se as u,B as ut,z as v,J as vt,tt as w,ut as wt,Z as x,K as xt,Ge as y,Y as yt,be as z};