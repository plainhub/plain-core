import{X as e,Y as t,i as n}from"./chunk-gql-client-D4exd6l9.js";import{ct as r}from"./chunk-http-CQ0NUPIp.js";import{_ as i}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{A as a,F as o,L as s,j as c,tt as l,x as u}from"./chunk-_plugin-vue_export-helper-VlZWXiHw.js";import{C as d,E as f,S as p,T as m,_ as h,a as g,b as _,c as v,d as y,f as b,g as x,h as S,i as C,l as w,m as ee,n as te,o as T,p as E,r as D,s as O,t as k,u as A,v as j,w as M,x as N,y as P}from"./chunk-fragments-QktaPh7B.js";function F(n){return n instanceof r?n.status===403?e.RemoteAccessDisabled:n.message:t.NetworkError}function I(e){if(e)return typeof e==`function`?e():e}function L(e){let t=i(!1),s=i();async function d(i,a=!1){if(!(e.enabled&&!e.enabled())){t.value=!0;try{let t=i??I(e.variables),r=await n(typeof e.document==`function`?e.document():e.document,t,{fresh:a});r.errors?.length?e.handle(r.data,r.errors[0].message):(s.value=r.data,e.handle(r.data,``))}catch(t){if(t instanceof r&&t.canceled)return;e.handle(void 0,F(t))}finally{t.value=!1}}}d();let f=!0;return u()&&(o(()=>{f=!1}),c(()=>{f=!0})),typeof e.variables==`function`&&l(e.variables,async()=>{await a(),f&&d()},{deep:!0}),typeof e.document==`function`&&l(e.document,async()=>{await a(),f&&d()}),e.enabled&&l(e.enabled,async(e,t)=>{await a(),f&&e&&!t&&d()}),{loading:t,result:s,refetch:d}}function R(e){let t=i(!1),a=i(),c=0,l=0,d=0,f,p=0;function m(){p++,d=0,f=void 0,t.value=!1}u()&&(o(m),s(m));async function h(i,o={}){o.force&&m();let s=p,u=++c,h=o.latest?++l:void 0,g=i??I(e.variables),_=g?{...g}:void 0,v={variables:_,requestId:u,meta:o.meta};o.latest?f=u:d++,t.value=!0;try{let t=typeof e.document==`function`?e.document():e.document,r=o.force?await n(t,_,{fresh:!0}):await n(t,_);if(s!==p||o.latest&&h!==l)return;r.errors?.length?e.handle(r.data,r.errors[0].message,v):(a.value=r.data,e.handle(r.data,``,v))}catch(t){if(s!==p||t instanceof r&&t.canceled)return;(!o.latest||h===l)&&e.handle(void 0,F(t),v)}finally{s===p&&(o.latest?f===u&&(f=void 0):d--,t.value=d>0||f!==void 0)}}return{loading:t,result:a,fetch:h}}var z=`
  query ($query: String!) {
    chatItems(query: $query, offset: 0, limit: 200, sortBy: NEWEST_FIRST) {
      ...ChatItemFragment
    }
  }
  ${v}
`;`${v}`;var B=`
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
  ${v}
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
${O}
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
  ${d}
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
  ${N}
`,Y=`
  query smsConversations($offset: Int!, $limit: Int!, $query: String!) {
    smsConversations(query: $query, offset: $offset, limit: $limit) {
      ...SmsConversationWithAddressesFragment
    }
    smsConversationCount(query: $query)
  }
  ${p}
`,X=`
  query contacts($offset: Int!, $limit: Int!, $query: String!) {
    contacts(query: $query, offset: $offset, limit: $limit) {
      ...ContactFragment
    }
    contactCount(query: $query)
  }
  ${A}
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
  ${T}
`,ne=`
  query images($offset: Int!, $limit: Int!, $query: String!, $sortBy: ImageSortBy!) {
    images(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...ImageFragment
    }
    imageCount(query: $query)
  }
  ${h}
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
  query videos($offset: Int!, $limit: Int!, $query: String!, $sortBy: VideoSortBy!) {
    videos(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...VideoFragment
    }
    videoCount(query: $query)
  }
  ${f}
`,oe=`
  query audios($offset: Int!, $limit: Int!, $query: String!, $sortBy: AudioSortBy!) {
    items: audios(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...AudioFragment
    }
    total: audioCount(query: $query)
  }
  ${te}
`,se=`
  query files($root: String!, $offset: Int!, $limit: Int!, $query: String!, $sortBy: FileSortBy!) {
    files(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...FileFragment
    }
  }
  ${x}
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
  ${x}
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
  ${k}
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
  ${D}
`,he=`
  query tags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
  }
  ${M}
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
  ${m}
`,ve=`
  query note($id: ID!) {
    note(id: $id) {
      ...NoteFragment
    }
  }
  ${j}
`,ye=`
  query {
    feeds {
      ...FeedFragment
    }
  }
  ${S}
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
  ${m}
`,xe=`
  query feedsTags($type: DataType!) {
    tags(type: $type) {
      ...TagFragment
    }
    feeds {
      ...FeedFragment
    }
  }
  ${S}
  ${M}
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
  ${M}
`,Ce=`
  query feedEntry($id: ID!) {
    feedEntry(id: $id) {
      ...FeedEntryFragment
      feed {
        ...FeedFragment
      }
    }
  }
  ${S}
  ${ee}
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
  query docs($offset: Int!, $limit: Int!, $query: String!, $sortBy: DocSortBy!) {
    items: docs(query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      ...DocFragment
    }
    total: docCount(query: $query)
  }
  ${E}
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
  ${N}
`,Fe=`
  query {
    archivedSmsConversations(query: "", offset: 0, limit: 200) {
      ...SmsConversationWithAddressesFragment
    }
  }
  ${p}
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
  ${_}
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
  ${P}
`,We=`
  query clipboardItems($offset: Int!, $limit: Int!, $query: String!) {
    clipboardItems(query: $query, offset: $offset, limit: $limit) {
      ...ClipboardItemFragment
    }
    clipboardItemCount(query: $query)
  }
  ${w}
`,Ge=`
  query {
    deviceInfo {
      ...DeviceInfoFragment
    }
    deviceStatus {
      ...DeviceStatusFragment
    }
  }
  ${y}
  ${b}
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
  ${C}
  ${g}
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
  ${x}
`,ot=`
  subscription fileSearchResults($root: String!, $query: String!, $offset: Int!, $limit: Int!, $sortBy: FileSortBy!) {
    fileSearchResults(root: $root, query: $query, offset: $offset, limit: $limit, sortBy: $sortBy) {
      items { ...FileFragment }
      count
      offset
      complete
    }
  }
  ${x}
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
`,ut=`
  query fileTasks($query: String!, $offset: Int!, $limit: Int!) {
    fileTasks(query: $query, offset: $offset, limit: $limit) { id type status error completedPaths }
  }
`;export{pe as $,De as A,ie as B,et as C,lt as Ct,Ke as D,Ge as E,ae as Et,be as F,we as G,ot as H,Ae as I,at as J,re as K,Ce as L,st as M,ct as N,ce as O,de as P,ge as Q,ye as R,$ as S,he as St,$e as T,Oe as Tt,ut as U,G as V,se as W,L as X,R as Y,ze as Z,z as _,J as _t,rt as a,Ue as at,Z as b,K as bt,Te as c,Le as ct,nt as d,Qe as dt,Xe as et,Se as f,le as ft,V as g,q as gt,W as h,Be as ht,qe as i,_e as it,Ee as j,ue as k,me as l,B as lt,Q as m,Ve as mt,fe as n,Ie as nt,Pe as o,ke as ot,Me as p,He as pt,ne as q,Je as r,ve as rt,Fe as s,Re as st,H as t,it as tt,oe as u,Ze as ut,We as v,Y as vt,tt as w,Ye as wt,X as x,U as xt,je as y,Ne as yt,xe as z};