import{i as e}from"./chunk-gql-client-EBphqS51.js";import{et as t}from"./chunk-http-B7fikZ2C.js";import{_ as n}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{a as r,c as i,g as a,h as o,i as s,m as c,s as l,u,v as d,w as f}from"./chunk-fragments-QktaPh7B.js";function ee(r,i){let a=n(!1),o=[],s=i?[i]:[];async function c(n){a.value=!0;try{let i=await e(r.document,n,{dedupe:!1,...r.origin?{origin:!0}:{}});if(i.errors?.length)throw t.fromGraphql(i.errors[0]);for(let e of o)e(i);return i}catch(e){if(e instanceof t&&e.canceled)return;for(let t of s)t(e);return}finally{a.value=!1}}function l(e){return o.push(e),{off:()=>{let t=o.indexOf(e);t>=0&&o.splice(t,1)}}}function u(e){return s.push(e),{off:()=>{let t=s.indexOf(e);t>=0&&s.splice(t,1)}}}return{mutate:c,loading:a,onDone:l,onError:u}}async function te(e,t){return await e(t)!=null}var p=`
  mutation {
    clearAppLogs
  }
`,m=`
  mutation setPref($key: String!, $value: JSON!) {
    setPref(key: $key, value: $value)
  }
`,h=`
  mutation updateDeviceName($name: String!) {
    updateDeviceName(name: $name)
  }
`,g=`
  mutation forwardChatItem($id: ID!, $targets: [String!]!, $note: String) {
    forwardChatItem(id: $id, targets: $targets, note: $note) {
      ...ChatItemFragment
    }
  }
  ${i}
`,_=`
  mutation createShare($input: ShareInput!) {
    createShare(input: $input) { id url }
  }
`,v=`
  mutation sendChatItems($id: ID!, $targets: [String!]!, $content: ChatContentInput!) {
    sendChatItems(id: $id, targets: $targets, content: $content) {
      ...ChatItemFragment
    }
  }
  ${i}
`,y=`
  mutation updateChatItem($id: ID!, $content: ChatContentInput!) {
    updateChatItem(id: $id, content: $content) { ...ChatItemFragment }
  }
  ${i}
`,b=`
  mutation deleteChatItem($id: ID!) {
    deleteChatItem(id: $id)
  }
`,x=`
  mutation deleteChatItems($query: String!) {
    deleteChatItems(query: $query) {
      affectedCount
    }
  }
`,S=`
  mutation retryChatItem($id: ID!) {
    retryChatItem(id: $id) {
      ...ChatItemFragment
    }
  }
  ${i}
`,C=`
  mutation createChatChannel($name: String!) {
    createChatChannel(name: $name) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,w=`
  mutation updateChatChannel($id: ID!, $name: String!) {
    updateChatChannel(id: $id, name: $name) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,T=`
  mutation deleteChatChannel($id: ID!) {
    deleteChatChannel(id: $id)
  }
`,E=`
  mutation deletePeer($peerId: ID!) {
    deletePeer(peerId: $peerId)
  }
`,D=`
  mutation unpairPeer($peerId: ID!) {
    unpairPeer(peerId: $peerId)
  }
`,O=`
  mutation leaveChatChannel($id: ID!) {
    leaveChatChannel(id: $id)
  }
`,k=`
  mutation addChatChannelMember($id: ID!, $peerId: ID!) {
    addChatChannelMember(id: $id, peerId: $peerId) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,A=`
  mutation removeChatChannelMember($id: ID!, $peerId: ID!) {
    removeChatChannelMember(id: $id, peerId: $peerId) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,j=`
  mutation acceptChatChannelInvite($id: ID!) {
    acceptChatChannelInvite(id: $id)
  }
`,M=`
  mutation declineChatChannelInvite($id: ID!) {
    declineChatChannelInvite(id: $id)
  }
`,N=`
  mutation createDir($path: String!) {
    createDir(path: $path) {
      ...FileFragment
    }
  }
  ${a}
`,P=`
  mutation writeTextFile($path: String!, $content: String!, $overwrite: Boolean!) {
    writeTextFile(path: $path, content: $content, overwrite: $overwrite) {
      ...FileFragment
    }
  }
  ${a}
`,F=`
  mutation renameFile($path: String!, $name: String!) {
    renameFile(path: $path, name: $name)
  }
`,I=`
  mutation copyFileToDirectory($src: String!, $directory: String!, $name: String!) {
    copyFileToDirectory(src: $src, directory: $directory, name: $name)
  }
`,L=`
  mutation copyFiles($src: [String!]!, $dst: String!) {
    copyFiles(src: $src, dst: $dst) { id status error completedPaths }
  }
`,R=`
  mutation moveFiles($src: [String!]!, $dst: String!) {
    moveFiles(src: $src, dst: $dst) { id status error completedPaths }
  }
`,z=`
  mutation recordMediaPlay($mediaId: ID!, $type: PlaybackType!, $positionMs: Long!) {
    recordMediaPlay(mediaId: $mediaId, type: $type, positionMs: $positionMs)
  }
`,B=`
  mutation saveMediaPlayProgress($mediaId: ID!, $type: PlaybackType!, $positionMs: Long!) {
    saveMediaPlayProgress(mediaId: $mediaId, type: $type, positionMs: $positionMs)
  }
`,V=`
  mutation selectAudio($mediaId: ID!) {
    selectAudio(mediaId: $mediaId) {
      mediaId
    }
  }
`,H=`
  mutation enqueueAndSelectAudio($mediaId: ID!, $query: String!) {
    addAudioToQueue(query: $query)
    selectAudio(mediaId: $mediaId) {
      mediaId
    }
  }
`,U=`
  mutation updateAudioPlayMode($mode: MediaPlayMode!) {
    updateAudioPlayMode(mode: $mode)
  }
`,W=`
  mutation removeAudioFromQueue($mediaId: ID!) {
    removeAudioFromQueue(mediaId: $mediaId)
  }
`,G=`
  mutation addAudioToQueue($query: String!) {
    addAudioToQueue(query: $query)
  }
`,K=`
  mutation clearAudioQueue {
    clearAudioQueue
  }
`,q=`
  mutation reorderAudioQueue($mediaIds: [ID!]!) {
    reorderAudioQueue(mediaIds: $mediaIds)
  }
`,J=`
  mutation deleteMediaItems($type: MediaDataType!, $query: String!) {
    deleteMediaItems(type: $type, query: $query) {
      affectedCount
      confirmationId
    }
  }
`,Y=`
  mutation trashMediaItems($type: MediaDataType!, $query: String!) {
    trashMediaItems(type: $type, query: $query) {
      affectedCount
    }
  }
`,X=`
  mutation restoreMediaItems($type: MediaDataType!, $query: String!) {
    restoreMediaItems(type: $type, query: $query) {
      affectedCount
    }
  }
`,Z=`
  mutation moveMediaItems($type: MediaDataType!, $query: String!, $destDir: String!) {
    moveMediaItems(type: $type, query: $query, destDir: $destDir) {
      affectedCount
    }
  }
`,Q=`
  mutation trashSms($query: String!) {
    trashSms(query: $query) {
      affectedCount
    }
  }
`,ne=`
  mutation restoreSms($query: String!) {
    restoreSms(query: $query) {
      affectedCount
    }
  }
`,re=`
  mutation deleteSms($query: String!) {
    deleteSms(query: $query) {
      affectedCount
    }
  }
`,ie=`
  mutation removeFromTags($type: DataType!, $tagIds: [ID!]!, $query: String!) {
    removeFromTags(type: $type, tagIds: $tagIds, query: $query)
  }
`,ae=`
  mutation addToTags($type: DataType!, $tagIds: [ID!]!, $query: String!) {
    addToTags(type: $type, tagIds: $tagIds, query: $query)
  }
`,oe=`
  mutation updateTagRelations($type: DataType!, $keys: [String!]!, $addTagIds: [ID!]!, $removeTagIds: [ID!]!) {
    updateTagRelations(type: $type, keys: $keys, addTagIds: $addTagIds, removeTagIds: $removeTagIds)
  }
`,se=`
  mutation createTag($type: DataType!, $name: String!) {
    createTag(type: $type, name: $name) {
      ...TagFragment
    }
  }
  ${f}
`,ce=`
  mutation updateTag($id: ID!, $name: String!) {
    updateTag(id: $id, name: $name) {
      ...TagFragment
    }
  }
  ${f}
`,le=`
  mutation deleteTag($id: ID!) {
    deleteTag(id: $id)
  }
`,ue=`
  mutation addFavoriteFolder($rootPath: String!, $fullPath: String!) {
    addFavoriteFolder(rootPath: $rootPath, fullPath: $fullPath) {
      rootPath
      fullPath
    }
  }
`,de=`
  mutation removeFavoriteFolder($fullPath: String!) {
    removeFavoriteFolder(fullPath: $fullPath) {
      rootPath
      fullPath
      alias
    }
  }
`,fe=`
  mutation refreshVolumeSizes {
    refreshVolumeSizes
  }
`,pe=`
  mutation setVolumeName($id: ID!, $name: String!) {
    setVolumeName(id: $id, name: $name)
  }
`,me=`
  mutation setFavoriteFolderAlias($fullPath: String!, $alias: String!) {
    setFavoriteFolderAlias(fullPath: $fullPath, alias: $alias) {
      rootPath
      fullPath
      alias
    }
  }
`,he=`
  mutation createNote($input: NoteInput!) {
    createNote(input: $input) {
      ...NoteFragment
    }
  }
  ${d}
`,ge=`
  mutation updateNote($id: ID!, $input: NoteInput!) {
    updateNote(id: $id, input: $input) {
      ...NoteFragment
    }
  }
  ${d}
`,_e=`
  mutation deleteNotes($query: String!) {
    deleteNotes(query: $query) {
      affectedCount
    }
  }
`,ve=`
  mutation trashNotes($query: String!) {
    trashNotes(query: $query) {
      affectedCount
    }
  }
`,ye=`
  mutation restoreNotes($query: String!) {
    restoreNotes(query: $query) {
      affectedCount
    }
  }
`,be=`
  mutation deleteFeedEntries($query: String!) {
    deleteFeedEntries(query: $query) {
      affectedCount
    }
  }
`,xe=`
  mutation deleteCalls($query: String!) {
    deleteCalls(query: $query) {
      affectedCount
    }
  }
`,Se=`
  mutation deleteContacts($query: String!) {
    deleteContacts(query: $query) {
      affectedCount
    }
  }
`,Ce=`
  mutation createFeed($url: String!, $fetchContent: Boolean!) {
    createFeed(url: $url, fetchContent: $fetchContent) {
      ...FeedFragment
    }
  }
  ${o}
`,we=`
  mutation importFeeds($content: String!) {
    importFeeds(content: $content)
  }
`,Te=`
  mutation relaunchApp {
    relaunchApp
  }
`,Ee=`
  mutation openAccessibilitySettings {
    openAccessibilitySettings
  }
`,De=`
  mutation requestAccess($feature: AccessFeature!) {
    requestAccess(feature: $feature)
  }
`,Oe=`
  mutation deleteFeed($id: ID!) {
    deleteFeed(id: $id)
  }
`,ke=`
  mutation updateFeed($id: ID!, $name: String!, $fetchContent: Boolean!) {
    updateFeed(id: $id, name: $name, fetchContent: $fetchContent) {
      ...FeedFragment
    }
  }
  ${o}
`,Ae=`
  mutation syncFeeds($id: ID) {
    syncFeeds(id: $id)
  }
`,je=`
  mutation syncFeedEntryContent($id: ID!) {
    syncFeedEntryContent(id: $id) {
      ...FeedEntryFragment
      feed {
        ...FeedFragment
      }
    }
  }
  ${o}
  ${c}
`,Me=`
  mutation call($number: String!, $showDialer: Boolean!) {
    call(number: $number, showDialer: $showDialer)
  }
`,Ne=`
  mutation setClipboard($text: String!) {
    setClipboard(text: $text)
  }
`,Pe=`
  mutation sendSms($number: String!, $body: String!, $attachmentPaths: [String!]! = [], $subscriptionId: Int, $requestId: String!) {
    sendSms(number: $number, body: $body, attachmentPaths: $attachmentPaths, subscriptionId: $subscriptionId, requestId: $requestId) {
      requestId
      requiresConfirmation
    }
  }
`,Fe=`
  mutation archiveSmsConversation($id: ID!) {
    archiveSmsConversation(id: $id)
  }
`,Ie=`
  mutation unarchiveSmsConversation($id: ID!) {
    unarchiveSmsConversation(id: $id)
  }
`,Le=`
  mutation uninstallPackages($id: ID!) {
    uninstallPackages(ids: [$id])
  }
`,Re=`
  mutation installPackage($path: String!) {
    installPackage(path: $path) {
      id
      updatedAt
      isNew
    }
  }
`,ze=`
  mutation startScreenMirror($audio: Boolean!) {
    startScreenMirror(audio: $audio)
  }
`,Be=`
  mutation requestScreenMirrorAudio {
    requestScreenMirrorAudio
  }
`,Ve=`
  mutation stopScreenMirror {
    stopScreenMirror
  }
`,He=`
  mutation setTempValue($key: String!, $value: String!) {
    setTempValue(key: $key, value: $value) {
      key
      value
    }
  }
`,Ue=`
  mutation deleteNotifications($ids: [ID!]!) {
    deleteNotifications(ids: $ids) {
      affectedCount
    }
  }
`,We=`
  mutation replyNotification($id: ID!, $actionIndex: Int!, $text: String!) {
    replyNotification(id: $id, actionIndex: $actionIndex, text: $text)
  }
`,Ge=`
  mutation deleteClipboardItems($query: String!) {
    deleteClipboardItems(query: $query) {
      affectedCount
    }
  }
`,Ke=`
  mutation updateScreenMirrorQuality($mode: ScreenMirrorMode!) {
    updateScreenMirrorQuality(mode: $mode)
  }
`,qe=`
  mutation saveFeedEntriesToNotes($query: String!) {
    saveFeedEntriesToNotes(query: $query)
  }
`,Je=`
  mutation mergeChunks($fileId: String!, $totalChunks: Int!, $path: String!, $replace: Boolean!, $totalSize: Long!) {
    mergeChunks(fileId: $fileId, totalChunks: $totalChunks, path: $path, replace: $replace, totalSize: $totalSize) {
      status
      value
      mergedSize
      error
    }
  }
`,Ye=`
  mutation mergeAppFileChunks($fileId: String!, $totalChunks: Int!, $fileName: String!, $totalSize: Long!) {
    mergeAppFileChunks(fileId: $fileId, totalChunks: $totalChunks, fileName: $fileName, totalSize: $totalSize) {
      status
      value
      mergedSize
      error
    }
  }
`,Xe=`
  mutation deleteChunks($fileId: String!) {
    deleteChunks(fileId: $fileId)
  }
`,Ze=`
  mutation startPomodoro($durationSec: Int!) {
    startPomodoro(durationSec: $durationSec) { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,Qe=`
  mutation stopPomodoro {
    stopPomodoro { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,$e=`
  mutation pausePomodoro {
    pausePomodoro { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,et=`mutation logout { logout }`,tt=`
  mutation importBookmarks($content: String!) {
    importBookmarks(content: $content) { affectedCount }
  }
`,nt=`
  mutation addBookmarks($urls: [String!]!, $groupId: ID) {
    addBookmarks(urls: $urls, groupId: $groupId) {
      ...BookmarkFragment
    }
  }
  ${s}
`,rt=`
  mutation updateBookmark($id: ID!, $input: BookmarkInput!) {
    updateBookmark(id: $id, input: $input) {
      ...BookmarkFragment
    }
  }
  ${s}
`,it=`
  mutation deleteBookmarks($ids: [ID!]!) {
    deleteBookmarks(ids: $ids) {
      affectedCount
    }
  }
`,at=`
  mutation recordBookmarkClick($id: ID!) {
    recordBookmarkClick(id: $id)
  }
`,ot=`
  mutation createBookmarkGroup($name: String!) {
    createBookmarkGroup(name: $name) {
      ...BookmarkGroupFragment
    }
  }
  ${r}
`,st=`
  mutation updateBookmarkGroup($id: ID!, $name: String!, $collapsed: Boolean!, $sortOrder: Int!) {
    updateBookmarkGroup(id: $id, name: $name, collapsed: $collapsed, sortOrder: $sortOrder) {
      ...BookmarkGroupFragment
    }
  }
  ${r}
`,ct=`
  mutation deleteBookmarkGroup($id: ID!) {
    deleteBookmarkGroup(id: $id)
  }
`,lt=`
  mutation trashFiles($paths: [String!]!) {
    trashFiles(paths: $paths) { id status error completedPaths }
  }
`,ut=`
  mutation restoreFiles($paths: [String!]!) {
    restoreFiles(paths: $paths) { id status error completedPaths }
  }
`,dt=`
  mutation deleteFileTasks($query: String!) {
    deleteFileTasks(query: $query)
  }
`,ft=`
  mutation deleteFiles($paths: [String!]!) {
    deleteFiles(paths: $paths) { id status error completedPaths }
  }
`,pt=`
  mutation { importImageSearchModel }
`,mt=`
  mutation { enableImageSearch }
`,ht=`
  mutation { disableImageSearch }
`,gt=`
  mutation { cancelImageModelDownload }
`,_t=`
  mutation startImageIndex($force: Boolean) {
    startImageIndex(force: $force)
  }
`,vt=`
  mutation { cancelImageIndex }
`,yt=`
  mutation createContact($input: ContactInput!) {
    createContact(input: $input) {
      ...ContactFragment
    }
  }
  ${u}
`,bt=`
  mutation updateContact($id: ID!, $input: ContactInput!) {
    updateContact(id: $id, input: $input) {
      ...ContactFragment
    }
  }
  ${u}
`,xt=`
  mutation DeleteNote($query: String!) {
    deleteNotes(query: $query) {
      affectedCount
    }
  }
`,St=`
  mutation deleteFeedEntry($query: String!) {
    deleteFeedEntries(query: $query) {
      affectedCount
    }
  }
`,Ct=`
  mutation removePref($key: String!) {
    removePref(key: $key)
  }
`,wt=`
  mutation DeleteDbTableRows($table: String!, $keys: [JSON!]!) {
    deleteDbTableRows(table: $table, keys: $keys) { affectedCount }
  }
`,Tt=`
  mutation StartDiscovery {
    startDiscovery
  }
`,Et=`
  mutation StopDiscovery {
    stopDiscovery
  }
`,$=`
  mutation PairDevice($peerId: ID!, $input: PairPeerInput!) {
    pairPeer(peerId: $peerId, input: $input)
  }
`,Dt=`
  mutation cancelPairing($peerId: ID!) {
    cancelPairing(peerId: $peerId)
  }
`,Ot=`
  mutation respondToPairing($peerId: ID!, $accepted: Boolean!) {
    respondToPairing(peerId: $peerId, accepted: $accepted)
  }
`,kt=`
  mutation createDownload($input: DownloadInput!) {
    createDownload(input: $input) { id }
  }
`,At=`
  mutation pauseDownload($id: ID!) { pauseDownload(id: $id) }
`,jt=`
  mutation resumeDownload($id: ID!) { resumeDownload(id: $id) }
`,Mt=`
  mutation retryDownload($id: ID!) { retryDownload(id: $id) }
`,Nt=`
  mutation pauseFileIndex($volumeId: ID) { pauseFileIndex(volumeId: $volumeId) }
`,Pt=`
  mutation resumeFileIndex($volumeId: ID) { resumeFileIndex(volumeId: $volumeId) }
`,Ft=`
  mutation stopFileIndex($volumeId: ID) { stopFileIndex(volumeId: $volumeId) }
`,It=`
  mutation formatDisk($id: ID!) {
    formatDisk(id: $id)
  }
`;export{tt as $,Et as $t,b as A,ut as At,ft as B,B as Bt,_ as C,oe as Cn,Ct,it as D,De as Dt,ct as E,We as Et,wt as F,Pt as Ft,E as G,me as Gt,xt as H,v as Ht,be as I,S as It,ht as J,pe as Jt,re as K,m as Kt,St as L,Mt as Lt,Xe as M,ye as Mt,Ge as N,ne as Nt,xe as O,Be as Ot,Se as P,jt as Pt,g as Q,ze as Qt,Oe as R,te as Rt,he as S,ce as Sn,ie as St,M as T,q as Tt,_e as U,Pe as Ut,J as V,V as Vt,Ue as W,Ne as Wt,H as X,_t as Xt,mt as Y,Tt as Yt,It as Z,Ze as Zt,C as _,bt as _n,fe as _t,ue as a,lt as an,et as at,kt as b,ge as bn,A as bt,Me as c,Q as cn,R as ct,Dt as d,D as dn,$ as dt,Ft as en,we as et,p as f,U as fn,At as ft,ot as g,y as gn,z as gt,L as h,w as hn,at as ht,k as i,Ae as in,O as it,x as j,X as jt,T as k,Ot as kt,vt as l,Ie as ln,Z as lt,I as m,st as mn,$e as mt,G as n,Ve as nn,ee as nt,ae as o,Y as on,Ye as ot,K as p,rt as pn,Nt as pt,le as q,He as qt,nt as r,je as rn,Re as rt,Fe as s,ve as sn,Je as st,j as t,Qe as tn,pt as tt,gt as u,Le as un,Ee as ut,yt as v,h as vn,Te as vt,se as w,P as wn,F as wt,Ce as x,Ke as xn,de as xt,N as y,ke as yn,W as yt,dt as z,qe as zt};