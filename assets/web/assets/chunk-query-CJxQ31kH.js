import{$ as e,i as t}from"./chunk-gql-client-9heuq2qA.js";import{et as n}from"./chunk-http-BF25ouYf.js";import{_ as r}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{A as i,F as a,L as o,j as s,tt as c,x as l}from"./chunk-_plugin-vue_export-helper-ClPUnndE.js";import{C as u,E as d,S as f,T as p,_ as m,a as h,b as g,c as _,d as v,f as y,g as b,h as x,i as S,l as C,m as w,n as ee,o as te,p as T,r as E,s as D,t as O,u as k,v as A,w as j,x as M,y as N}from"./chunk-fragments-QktaPh7B.js";function P(t){return t instanceof n?t.message:e.NetworkError}function F(e){if(e)return typeof e==`function`?e():e}function I(e){let o=r(!1),u=r();async function d(r,i=!1){if(!(e.enabled&&!e.enabled())){o.value=!0;try{let n=r??F(e.variables),a=await t(typeof e.document==`function`?e.document():e.document,n,{fresh:i});a.errors?.length?e.handle(a.data,a.errors[0].message):(u.value=a.data,e.handle(a.data,``))}catch(t){if(t instanceof n&&t.canceled)return;e.handle(void 0,P(t))}finally{o.value=!1}}}d();let f=!0;return l()&&(a(()=>{f=!1}),s(()=>{f=!0})),typeof e.variables==`function`&&c(e.variables,async()=>{await i(),f&&d()},{deep:!0}),typeof e.document==`function`&&c(e.document,async()=>{await i(),f&&d()}),e.enabled&&c(e.enabled,async(e,t)=>{await i(),f&&e&&!t&&d()}),{loading:o,result:u,refetch:d}}function L(e){let i=r(!1),s=r(),c=0,u=0,d=0,f,p=0;function m(){p++,d=0,f=void 0,i.value=!1}l()&&(a(m),o(m));async function h(r,a={}){a.force&&m();let o=p,l=++c,h=a.latest?++u:void 0,g=r??F(e.variables),_=g?{...g}:void 0,v={variables:_,requestId:l,meta:a.meta};a.latest?f=l:d++,i.value=!0;try{let n=typeof e.document==`function`?e.document():e.document,r=a.force?await t(n,_,{fresh:!0}):await t(n,_);if(o!==p||a.latest&&h!==u)return;r.errors?.length?e.handle(r.data,r.errors[0].message,v):(s.value=r.data,e.handle(r.data,``,v))}catch(t){if(o!==p||t instanceof n&&t.canceled)return;(!a.latest||h===u)&&e.handle(void 0,P(t),v)}finally{o===p&&(a.latest?f===l&&(f=void 0):d--,i.value=d>0||f!==void 0)}}return{loading:i,result:s,fetch:h}}var R=`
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
  query images($offset: Int!, $limit: Int!, $query: String!, $sortBy: ImageSortBy!, $skipCount: Boolean! = false) {
    images(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...ImageFragment
    }
    imageCount(query: $query) @skip(if: $skipCount)
  }
  ${m}
`,re=`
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
`,ie=`
  query($volumeId: ID) {
    fileIndexScanProgress(volumeId: $volumeId) { volumeId
      indexed
      pending
      total
      state
      error
    }
  }
`,ae=`
  query videos($offset: Int!, $limit: Int!, $query: String!, $sortBy: VideoSortBy!, $skipCount: Boolean! = false) {
    videos(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...VideoFragment
    }
    videoCount(query: $query) @skip(if: $skipCount)
  }
  ${d}
`,oe=`
  query audios($offset: Int!, $limit: Int!, $query: String!, $sortBy: AudioSortBy!, $skipCount: Boolean! = false) {
    items: audios(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...AudioFragment
    }
    total: audioCount(query: $query) @skip(if: $skipCount)
  }
  ${ee}
`,se=`
  query files($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...FileFragment
    }
  }
  ${b}
`,ce=`
  query directoryEntries($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      path
      isDir
      isSystem
    }
  }
`,le=`
  query recentFiles {
    recentFiles {
      ...FileFragment
    }
  }
  ${b}
`,ue=`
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
`,de=`
  query {
    favoriteFolders {
      rootPath
      fullPath
      alias
    }
  }
`,fe=`
  query {
    app {
      ...AppFragment
    }
  }
  ${O}
`,pe=`
  query mediaPlayHistory($query: String!, $offset: Int!, $limit: Int!) {
    mediaPlayHistory(query: $query, offset: $offset, limit: $limit) {
      positionMs
    }
  }
`,me=`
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
`,he=`
  query tags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
  }
  ${j}
`,ge=`
  query mediaBuckets($type: MediaDataType!) {
    mediaBuckets(type: $type) {
      id
      name
      itemCount
      coverItems { path updatedAt thumbHash }
    }
  }
`,_e=`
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
`,ve=`
  query note($id: ID!) {
    note(id: $id) {
      ...NoteFragment
    }
  }
  ${A}
`,ye=`
  query {
    feeds {
      ...FeedFragment
    }
  }
  ${x}
`,be=`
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
`,xe=`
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
`,Se=`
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
`,Ce=`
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
`,we=`
  query imageCount($query: String!) {
    total: imageCount(query: $query)
    trash: imageCount(query: "trash:true")
  }
`,Te=`
  query audioCount($query: String!) {
    total: audioCount(query: $query)
    trash: audioCount(query: "trash:true")
  }
`,Ee=`
  query docs($offset: Int!, $limit: Int!, $query: String!, $sortBy: DocSortBy!, $skipCount: Boolean! = false) {
    items: docs(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...DocFragment
    }
    total: docCount(query: $query) @skip(if: $skipCount)
  }
  ${T}
`,De=`
  query docCount($query: String!) {
    total: docCount(query: $query)
    trash: docCount(query: "trash:true")
    extGroups: docExtGroups {
      ext
      count
    }
  }
`,Oe=`
  query videoCount($query: String!) {
    total: videoCount(query: $query)
    trash: videoCount(query: "trash:true")
  }
`,ke=`
  query {
    total: packageCount(query: "")
    system: packageCount(query: "type:SYSTEM")
  }
`,Ae=`
  query {
    total: feedEntryCount(query: "")
    today: feedEntryCount(query: "today:true")
    feedEntryCounts {
      feedId
      count
    }
  }
`,je=`
  query {
    total: contactCount(query: "")
  }
`,Me=`
  query {
    total: callCount(query: "")
    incoming: callCount(query: "type:INCOMING")
    outgoing: callCount(query: "type:OUTGOING")
    missed: callCount(query: "type:MISSED")
  }
`,Ne=`
  query {
    smsBoxCounts {
      total
      inbox
      sent
      drafts
    }
  }
`,Pe=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationFragment
    }
  }
  ${M}
`,Fe=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationWithAddressesFragment
    }
  }
  ${f}
`,Ie=`
  query {
    total: noteCount(query: "")
    trash: noteCount(query: "trash:true")
  }
`,Le=`
  query packages($offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    packages(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...PackageFragment
    }
    packageCount(query: $query)
  }
  ${g}
`,Re=`
  query packageStatuses($ids: [ID!]!) {
    packageStatuses(ids: $ids) {
      id
      exists
      updatedAt
    }
  }
`,ze=`
  query {
    isScreenMirroring
    screenMirrorControlEnabled
    screenMirrorQuality {
      mode
      resolution
    }
  }
`,Be=`
  query {
    screenMirrorVideoCodec {
      annexB
      keyFrame
    }
  }
`,Ve=`
  query {
    screenMirrorControlEnabled
  }
`,He=`
  mutation {
    requestScreenMirrorKeyFrame
  }
`,Ue=`
  query {
    notifications(query: "", offset: 0, limit: 200) {
      ...NotificationFragment
    }
  }
  ${N}
`,We=`
  query clipboardItems($offset: Int!, $limit: Int!, $query: String!) {
    clipboardItems(query: $query, offset: $offset, limit: $limit) {
      ...ClipboardItemFragment
    }
    clipboardItemCount(query: $query)
  }
  ${C}
`,Ge=`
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
`,Ke=`
  query {
    deviceStatus {
      batteryLevel
      charging
    }
  }
`,qe=`
  query AppLogs($offset: Int!, $limit: Int!) {
    appLogs(query: "", offset: $offset, limit: $limit)
  }
`,Je=`
  query {
    appLogPath
  }
`,$=`
  query {
    dbPath
  }
`,Ye=`
  query uploadedChunks($fileId: String!) {
    uploadedChunks(fileId: $fileId) { index sizeBytes }
  }
`,Xe=`
  query mergeStatus($fileId: String!) {
    mergeStatus(fileId: $fileId) {
      status
      value
      mergedSize
      error
    }
  }
`,Ze=`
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
`,Qe=`
  query {
    prefs
  }
`,$e=`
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
`,et=`
  query DbTableRowCount($table: String!) {
    dbTableRowCount(table: $table)
  }
`,tt=`
  query DbTableRows($table: String!, $offset: Int!, $limit: Int!) {
    dbTableRows(table: $table, offset: $offset, limit: $limit)
  }
`,nt=`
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
`,rt=`
  query appUpdate {
    appUpdate { currentVersion latestVersion hasUpdate url releaseName publishedAt }
  }
`,it=`
  query NearbyDevices {
    nearbyDevices { signaturePublicKey id name ips bestIp port deviceType version platform lastSeen status discoveryMethods remoteAccess }
    isDiscovering
  }
`,at=`
  query indexedFiles($query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    files: indexedFiles(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) { ...FileFragment }
    count: indexedFileCount(query: $query)
  }
  ${b}
`,ot=`
  subscription fileSearchResults($root: String!, $query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    fileSearchResults(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      items { ...FileFragment }
      count
      offset
      complete
    }
  }
  ${b}
`,st=`
  query exportFeeds {
    exportFeeds
  }
`,ct=`
  query exportNotes($query: String!) {
    exportNotes(query: $query)
  }
`,lt=`
  query trashedFiles($offset: Int!, $limit: Int!) {
    trashedFiles(query: "", offset: $offset, limit: $limit) {
      name path size updatedAt isDir childCount
    }
  }
`;export{pe as $,ue as A,xe as B,$ as C,lt as Ct,Ge as D,$e as E,ae as Et,de as F,we as G,G as H,be as I,at as J,re as K,Ae as L,Ee as M,st as N,Ke as O,ct as P,ge as Q,Ce as R,X as S,he as St,tt as T,Oe as Tt,ot as U,ie as V,se as W,I as X,L as Y,ze as Z,R as _,J as _t,rt as a,Ue as at,je as b,K as bt,Te as c,Le as ct,nt as d,Qe as dt,Xe as et,Se as f,le as ft,V as g,q as gt,W as h,Be as ht,qe as i,_e as it,De as j,ce as k,me as l,B as lt,Q as m,Ve as mt,fe as n,Ie as nt,Pe as o,ke as ot,Me as p,He as pt,ne as q,Je as r,ve as rt,Fe as s,Re as st,H as t,it as tt,oe as u,Ze as ut,z as v,Y as vt,et as w,Ye as wt,Z as x,U as xt,We as y,Ne as yt,ye as z};