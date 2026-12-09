import{Z as e,i as t}from"./chunk-gql-client-Dclg5uK8.js";import{et as n}from"./chunk-http-Dvxn-VVT.js";import{_ as r}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{A as i,F as a,L as o,j as s,tt as c,x as l}from"./chunk-_plugin-vue_export-helper-VlZWXiHw.js";import{C as u,E as d,S as f,T as p,_ as m,a as h,b as g,c as _,d as v,f as y,g as b,h as x,i as S,l as C,m as w,n as ee,o as te,p as T,r as E,s as D,t as O,u as k,v as A,w as j,x as M,y as N}from"./chunk-fragments-QktaPh7B.js";function P(t){return t instanceof n?t.message:e.NetworkError}function F(e){if(e)return typeof e==`function`?e():e}function I(e){let o=r(!1),u=r();async function d(r,i=!1){if(!(e.enabled&&!e.enabled())){o.value=!0;try{let n=r??F(e.variables),a=await t(typeof e.document==`function`?e.document():e.document,n,{fresh:i});a.errors?.length?e.handle(a.data,a.errors[0].message):(u.value=a.data,e.handle(a.data,``))}catch(t){if(t instanceof n&&t.canceled)return;e.handle(void 0,P(t))}finally{o.value=!1}}}d();let f=!0;return l()&&(a(()=>{f=!1}),s(()=>{f=!0})),typeof e.variables==`function`&&c(e.variables,async()=>{await i(),f&&d()},{deep:!0}),typeof e.document==`function`&&c(e.document,async()=>{await i(),f&&d()}),e.enabled&&c(e.enabled,async(e,t)=>{await i(),f&&e&&!t&&d()}),{loading:o,result:u,refetch:d}}function L(e){let i=r(!1),s=r(),c=0,u=0,d=0,f,p=0;function m(){p++,d=0,f=void 0,i.value=!1}l()&&(a(m),o(m));async function h(r,a={}){a.force&&m();let o=p,l=++c,h=a.latest?++u:void 0,g=r??F(e.variables),_=g?{...g}:void 0,v={variables:_,requestId:l,meta:a.meta};a.latest?f=l:d++,i.value=!0;try{let n=typeof e.document==`function`?e.document():e.document,r=a.force?await t(n,_,{fresh:!0}):await t(n,_);if(o!==p||a.latest&&h!==u)return;r.errors?.length?e.handle(r.data,r.errors[0].message,v):(s.value=r.data,e.handle(r.data,``,v))}catch(t){if(o!==p||t instanceof n&&t.canceled)return;(!a.latest||h===u)&&e.handle(void 0,P(t),v)}finally{o===p&&(a.latest?f===l&&(f=void 0):d--,i.value=d>0||f!==void 0)}}return{loading:i,result:s,fetch:h}}var R=`
  query ($query: String!) {
    chatItems(query: $query, offset: 0, limit: 200, sortBy: NEWEST_FIRST) {
      ...ChatItemFragment
    }
  }
  ${_}
`;`${_}`;var z=`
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
`,B=`
  query {
    chatConversations {
      id
      chat { ...ChatItemFragment }
    }
  }
  ${_}
`,V=`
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
`,H=`
  query ($type: DataType!, $keys: [String!]!) {
    tagRelations(type: $type, keys: $keys) {
      tagId
      key
    }
  }
`,U=`
  query {
    chatChannels {
      ...ChatChannelFragment
    }
  }
${D}
`,W=`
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
`,G=`
  query sms($offset: Int!, $limit: Int!, $query: String!) {
    sms(query: $query, offset: $offset, limit: $limit) {
      ...SmsFragment
    }
    smsCount(query: $query)
  }
  ${u}
`,K=`
  query {
    sims {
      id
      label
      number
      subscriptionId
    }
  }
`,q=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationFragment
    }
    smsConversationCount(query: $query)
  }
  ${M}
`,J=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationWithAddressesFragment
    }
    smsConversationCount(query: $query)
  }
  ${f}
`,Y=`
  query contacts($offset: Int!, $limit: Int!, $query: String!) {
    contacts(query: $query, offset: $offset, limit: $limit) {
      ...ContactFragment
    }
    contactCount(query: $query)
  }
  ${k}
`,X=`
  query {
    contactSources {
      name
      type
    }
  }
`,Z=`
  query calls($offset: Int!, $limit: Int!, $query: String!) {
    calls(query: $query, offset: $offset, limit: $limit) {
      ...CallFragment
    }
    callCount(query: $query)
  }
  ${te}
`,Q=`
  query images($offset: Int!, $limit: Int!, $query: String!, $sortBy: ImageSortBy!) {
    images(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...ImageFragment
    }
    imageCount(query: $query)
  }
  ${m}
`,ne=`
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
`,re=`
  query($volumeId: ID) {
    fileIndexScanProgress(volumeId: $volumeId) { volumeId
      indexed
      pending
      total
      state
      error
    }
  }
`,ie=`
  query videos($offset: Int!, $limit: Int!, $query: String!, $sortBy: VideoSortBy!) {
    videos(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...VideoFragment
    }
    videoCount(query: $query)
  }
  ${d}
`,ae=`
  query audios($offset: Int!, $limit: Int!, $query: String!, $sortBy: AudioSortBy!) {
    items: audios(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...AudioFragment
    }
    total: audioCount(query: $query)
  }
  ${ee}
`,oe=`
  query files($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...FileFragment
    }
  }
  ${b}
`,se=`
  query directoryEntries($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      path
      isDir
      isSystem
    }
  }
`,ce=`
  query recentFiles {
    recentFiles {
      ...FileFragment
    }
  }
  ${b}
`,le=`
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
`,ue=`
  query {
    favoriteFolders {
      rootPath
      fullPath
      alias
    }
  }
`,de=`
  query {
    app {
      ...AppFragment
    }
  }
  ${O}
`,fe=`
  query mediaPlayHistory($query: String!, $offset: Int!, $limit: Int!) {
    mediaPlayHistory(query: $query, offset: $offset, limit: $limit) {
      positionMs
    }
  }
`,pe=`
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
`,me=`
  query tags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
  }
  ${j}
`,he=`
  query mediaBuckets($type: MediaDataType!) {
    mediaBuckets(type: $type) {
      id
      name
      itemCount
      coverItems { path updatedAt thumbHash }
    }
  }
`,ge=`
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
`,_e=`
  query note($id: ID!) {
    note(id: $id) {
      ...NoteFragment
    }
  }
  ${A}
`,ve=`
  query {
    feeds {
      ...FeedFragment
    }
  }
  ${x}
`,ye=`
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
`,be=`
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
`,xe=`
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
`,Se=`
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
`,Ce=`
  query imageCount($query: String!) {
    total: imageCount(query: $query)
    trash: imageCount(query: "trash:true")
  }
`,we=`
  query audioCount($query: String!) {
    total: audioCount(query: $query)
    trash: audioCount(query: "trash:true")
  }
`,Te=`
  query docs($offset: Int!, $limit: Int!, $query: String!, $sortBy: DocSortBy!) {
    items: docs(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...DocFragment
    }
    total: docCount(query: $query)
  }
  ${T}
`,Ee=`
  query docCount($query: String!) {
    total: docCount(query: $query)
    trash: docCount(query: "trash:true")
    extGroups: docExtGroups {
      ext
      count
    }
  }
`,De=`
  query videoCount($query: String!) {
    total: videoCount(query: $query)
    trash: videoCount(query: "trash:true")
  }
`,Oe=`
  query {
    total: packageCount(query: "")
    system: packageCount(query: "type:SYSTEM")
  }
`,ke=`
  query {
    total: feedEntryCount(query: "")
    today: feedEntryCount(query: "today:true")
    feedEntryCounts {
      feedId
      count
    }
  }
`,Ae=`
  query {
    total: contactCount(query: "")
  }
`,je=`
  query {
    total: callCount(query: "")
    incoming: callCount(query: "type:INCOMING")
    outgoing: callCount(query: "type:OUTGOING")
    missed: callCount(query: "type:MISSED")
  }
`,Me=`
  query {
    smsBoxCounts {
      total
      inbox
      sent
      drafts
    }
  }
`,Ne=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationFragment
    }
  }
  ${M}
`,Pe=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationWithAddressesFragment
    }
  }
  ${f}
`,Fe=`
  query {
    total: noteCount(query: "")
    trash: noteCount(query: "trash:true")
  }
`,Ie=`
  query packages($offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    packages(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...PackageFragment
    }
    packageCount(query: $query)
  }
  ${g}
`,Le=`
  query packageStatuses($ids: [ID!]!) {
    packageStatuses(ids: $ids) {
      id
      exists
      updatedAt
    }
  }
`,Re=`
  query {
    isScreenMirroring
    screenMirrorControlEnabled
    screenMirrorQuality {
      mode
      resolution
    }
  }
`,ze=`
  query {
    screenMirrorVideoCodec {
      annexB
      keyFrame
    }
  }
`,Be=`
  query {
    screenMirrorControlEnabled
  }
`,Ve=`
  mutation {
    requestScreenMirrorKeyFrame
  }
`,He=`
  query {
    notifications(query: "", offset: 0, limit: 200) {
      ...NotificationFragment
    }
  }
  ${N}
`,Ue=`
  query clipboardItems($offset: Int!, $limit: Int!, $query: String!) {
    clipboardItems(query: $query, offset: $offset, limit: $limit) {
      ...ClipboardItemFragment
    }
    clipboardItemCount(query: $query)
  }
  ${C}
`,We=`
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
`,Ge=`
  query {
    deviceStatus {
      batteryLevel
      charging
    }
  }
`,Ke=`
  query AppLogs($offset: Int!, $limit: Int!) {
    appLogs(query: "", offset: $offset, limit: $limit)
  }
`,qe=`
  query {
    appLogPath
  }
`,Je=`
  query {
    dbPath
  }
`,$=`
  query uploadedChunks($fileId: String!) {
    uploadedChunks(fileId: $fileId) { index sizeBytes }
  }
`,Ye=`
  query mergeStatus($fileId: String!) {
    mergeStatus(fileId: $fileId) {
      status
      value
      mergedSize
      error
    }
  }
`,Xe=`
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
`,Ze=`
  query {
    prefs
  }
`,Qe=`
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
`,$e=`
  query DbTableRowCount($table: String!) {
    dbTableRowCount(table: $table)
  }
`,et=`
  query DbTableRows($table: String!, $offset: Int!, $limit: Int!) {
    dbTableRows(table: $table, offset: $offset, limit: $limit)
  }
`,tt=`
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
`,nt=`
  query appUpdate {
    appUpdate { currentVersion latestVersion hasUpdate url releaseName publishedAt }
  }
`,rt=`
  query NearbyDevices {
    nearbyDevices { signaturePublicKey id name ips bestIp port deviceType version platform lastSeen status discoveryMethods remoteAccess }
    isDiscovering
  }
`,it=`
  query indexedFiles($query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    files: indexedFiles(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) { ...FileFragment }
    count: indexedFileCount(query: $query)
  }
  ${b}
`,at=`
  subscription fileSearchResults($root: String!, $query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    fileSearchResults(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      items { ...FileFragment }
      count
      offset
      complete
    }
  }
  ${b}
`,ot=`
  query exportFeeds {
    exportFeeds
  }
`,st=`
  query exportNotes($query: String!) {
    exportNotes(query: $query)
  }
`,ct=`
  query trashedFiles($offset: Int!, $limit: Int!) {
    trashedFiles(query: "", offset: $offset, limit: $limit) {
      name path size updatedAt isDir childCount
    }
  }
`,lt=`
  query fileTasks($query: String!, $offset: Int!, $limit: Int!) {
    fileTasks(query: $query, offset: $offset, limit: $limit) { id type status error completedPaths }
  }
`;export{fe as $,Ee as A,re as B,$e as C,ct as Ct,Ge as D,We as E,ie as Et,ye as F,Ce as G,at as H,ke as I,it as J,ne as K,Se as L,ot as M,st as N,se as O,ue as P,he as Q,ve as R,Je as S,me as St,Qe as T,De as Tt,lt as U,W as V,oe as W,I as X,L as Y,Re as Z,R as _,q as _t,nt as a,He as at,X as b,G as bt,we as c,Ie as ct,tt as d,Ze as dt,Ye as et,xe as f,ce as ft,B as g,K as gt,U as h,ze as ht,Ke as i,ge as it,Te as j,le as k,pe as l,z as lt,Z as m,Be as mt,de as n,Fe as nt,Ne as o,Oe as ot,je as p,Ve as pt,Q as q,qe as r,_e as rt,Pe as s,Le as st,V as t,rt as tt,ae as u,Xe as ut,Ue as v,J as vt,et as w,$ as wt,Y as x,H as xt,Ae as y,Me as yt,be as z};