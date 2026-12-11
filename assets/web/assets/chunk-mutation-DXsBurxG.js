import{i as e}from"./chunk-gql-client-1elmN_MR.js";import{et as t}from"./chunk-http-JZKrj4z6.js";import{_ as n}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{a as r,c as i,g as a,h as o,i as s,m as c,s as l,u,v as d,w as f}from"./chunk-fragments-QktaPh7B.js";function ee(r,i){let a=n(!1),o=[],s=i?[i]:[];async function c(n){a.value=!0;try{let i=await e(r.document,n,{dedupe:!1,...r.origin?{origin:!0}:{}});if(i.errors?.length)throw t.fromGraphql(i.errors[0]);for(let e of o)e(i);return i}catch(e){if(e instanceof t&&e.canceled)return;for(let t of s)t(e);return}finally{a.value=!1}}function l(e){return o.push(e),{off:()=>{let t=o.indexOf(e);t>=0&&o.splice(t,1)}}}function u(e){return s.push(e),{off:()=>{let t=s.indexOf(e);t>=0&&s.splice(t,1)}}}return{mutate:c,loading:a,onDone:l,onError:u}}async function te(e,t){return await e(t)!=null}var p=`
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
  mutation deleteChatItems($query: String!) {
    deleteChatItems(query: $query) {
      affectedCount
    }
  }
`,x=`
  mutation retryChatItem($id: ID!) {
    retryChatItem(id: $id) {
      ...ChatItemFragment
    }
  }
  ${i}
`,S=`
  mutation createChatChannel($name: String!) {
    createChatChannel(name: $name) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,C=`
  mutation updateChatChannel($id: ID!, $name: String!) {
    updateChatChannel(id: $id, name: $name) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,w=`
  mutation deleteChatChannel($id: ID!) {
    deleteChatChannel(id: $id)
  }
`,T=`
  mutation deletePeer($peerId: ID!) {
    deletePeer(peerId: $peerId)
  }
`,E=`
  mutation unpairPeer($peerId: ID!) {
    unpairPeer(peerId: $peerId)
  }
`,D=`
  mutation leaveChatChannel($id: ID!) {
    leaveChatChannel(id: $id)
  }
`,O=`
  mutation addChatChannelMember($id: ID!, $peerId: ID!) {
    addChatChannelMember(id: $id, peerId: $peerId) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,k=`
  mutation removeChatChannelMember($id: ID!, $peerId: ID!) {
    removeChatChannelMember(id: $id, peerId: $peerId) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,A=`
  mutation acceptChatChannelInvite($id: ID!) {
    acceptChatChannelInvite(id: $id)
  }
`,j=`
  mutation declineChatChannelInvite($id: ID!) {
    declineChatChannelInvite(id: $id)
  }
`,M=`
  mutation createDir($path: String!) {
    createDir(path: $path) {
      ...FileFragment
    }
  }
  ${a}
`,N=`
  mutation writeTextFile($path: String!, $content: String!, $overwrite: Boolean!) {
    writeTextFile(path: $path, content: $content, overwrite: $overwrite) {
      ...FileFragment
    }
  }
  ${a}
`,P=`
  mutation renameFile($path: String!, $name: String!) {
    renameFile(path: $path, name: $name)
  }
`,F=`
  mutation copyFileToDirectory($src: String!, $directory: String!, $name: String!) {
    copyFileToDirectory(src: $src, directory: $directory, name: $name)
  }
`,I=`
  mutation copyFiles($src: [String!]!, $dst: String!) {
    copyFiles(src: $src, dst: $dst) { id status error completedPaths }
  }
`,L=`
  mutation moveFiles($src: [String!]!, $dst: String!) {
    moveFiles(src: $src, dst: $dst) { id status error completedPaths }
  }
`,R=`
  mutation recordMediaPlay($mediaId: ID!, $type: PlaybackType!, $positionMs: Long!) {
    recordMediaPlay(mediaId: $mediaId, type: $type, positionMs: $positionMs)
  }
`,z=`
  mutation saveMediaPlayProgress($mediaId: ID!, $type: PlaybackType!, $positionMs: Long!) {
    saveMediaPlayProgress(mediaId: $mediaId, type: $type, positionMs: $positionMs)
  }
`,B=`
  mutation selectAudio($mediaId: ID!) {
    selectAudio(mediaId: $mediaId) {
      mediaId
    }
  }
`,V=`
  mutation enqueueAndSelectAudio($mediaId: ID!, $query: String!) {
    addAudioToQueue(query: $query)
    selectAudio(mediaId: $mediaId) {
      mediaId
    }
  }
`,H=`
  mutation updateAudioPlayMode($mode: MediaPlayMode!) {
    updateAudioPlayMode(mode: $mode)
  }
`,U=`
  mutation removeAudioFromQueue($mediaId: ID!) {
    removeAudioFromQueue(mediaId: $mediaId)
  }
`,W=`
  mutation addAudioToQueue($query: String!) {
    addAudioToQueue(query: $query)
  }
`,G=`
  mutation clearAudioQueue {
    clearAudioQueue
  }
`,K=`
  mutation reorderAudioQueue($mediaIds: [ID!]!) {
    reorderAudioQueue(mediaIds: $mediaIds)
  }
`,q=`
  mutation deleteMediaItems($type: MediaDataType!, $query: String!) {
    deleteMediaItems(type: $type, query: $query) {
      affectedCount
      confirmationId
    }
  }
`,J=`
  mutation trashMediaItems($type: MediaDataType!, $query: String!) {
    trashMediaItems(type: $type, query: $query) {
      affectedCount
    }
  }
`,Y=`
  mutation restoreMediaItems($type: MediaDataType!, $query: String!) {
    restoreMediaItems(type: $type, query: $query) {
      affectedCount
    }
  }
`,X=`
  mutation moveMediaItems($type: MediaDataType!, $query: String!, $destDir: String!) {
    moveMediaItems(type: $type, query: $query, destDir: $destDir) {
      affectedCount
    }
  }
`,Z=`
  mutation trashSms($query: String!) {
    trashSms(query: $query) {
      affectedCount
    }
  }
`,Q=`
  mutation restoreSms($query: String!) {
    restoreSms(query: $query) {
      affectedCount
    }
  }
`,ne=`
  mutation deleteSms($query: String!) {
    deleteSms(query: $query) {
      affectedCount
    }
  }
`,re=`
  mutation removeFromTags($type: DataType!, $tagIds: [ID!]!, $query: String!) {
    removeFromTags(type: $type, tagIds: $tagIds, query: $query)
  }
`,ie=`
  mutation addToTags($type: DataType!, $tagIds: [ID!]!, $query: String!) {
    addToTags(type: $type, tagIds: $tagIds, query: $query)
  }
`,ae=`
  mutation updateTagRelations($type: DataType!, $keys: [String!]!, $addTagIds: [ID!]!, $removeTagIds: [ID!]!) {
    updateTagRelations(type: $type, keys: $keys, addTagIds: $addTagIds, removeTagIds: $removeTagIds)
  }
`,oe=`
  mutation createTag($type: DataType!, $name: String!) {
    createTag(type: $type, name: $name) {
      ...TagFragment
    }
  }
  ${f}
`,se=`
  mutation updateTag($id: ID!, $name: String!) {
    updateTag(id: $id, name: $name) {
      ...TagFragment
    }
  }
  ${f}
`,ce=`
  mutation deleteTag($id: ID!) {
    deleteTag(id: $id)
  }
`,le=`
  mutation addFavoriteFolder($rootPath: String!, $fullPath: String!) {
    addFavoriteFolder(rootPath: $rootPath, fullPath: $fullPath) {
      rootPath
      fullPath
    }
  }
`,ue=`
  mutation removeFavoriteFolder($fullPath: String!) {
    removeFavoriteFolder(fullPath: $fullPath) {
      rootPath
      fullPath
      alias
    }
  }
`,de=`
  mutation refreshVolumeSizes {
    refreshVolumeSizes
  }
`,fe=`
  mutation setVolumeName($id: ID!, $name: String!) {
    setVolumeName(id: $id, name: $name)
  }
`,pe=`
  mutation setFavoriteFolderAlias($fullPath: String!, $alias: String!) {
    setFavoriteFolderAlias(fullPath: $fullPath, alias: $alias) {
      rootPath
      fullPath
      alias
    }
  }
`,me=`
  mutation createNote($input: NoteInput!) {
    createNote(input: $input) {
      ...NoteFragment
    }
  }
  ${d}
`,he=`
  mutation updateNote($id: ID!, $input: NoteInput!) {
    updateNote(id: $id, input: $input) {
      ...NoteFragment
    }
  }
  ${d}
`,ge=`
  mutation deleteNotes($query: String!) {
    deleteNotes(query: $query) {
      affectedCount
    }
  }
`,_e=`
  mutation trashNotes($query: String!) {
    trashNotes(query: $query) {
      affectedCount
    }
  }
`,ve=`
  mutation restoreNotes($query: String!) {
    restoreNotes(query: $query) {
      affectedCount
    }
  }
`,ye=`
  mutation deleteFeedEntries($query: String!) {
    deleteFeedEntries(query: $query) {
      affectedCount
    }
  }
`,be=`
  mutation deleteCalls($query: String!) {
    deleteCalls(query: $query) {
      affectedCount
    }
  }
`,xe=`
  mutation deleteContacts($query: String!) {
    deleteContacts(query: $query) {
      affectedCount
    }
  }
`,Se=`
  mutation createFeed($url: String!, $fetchContent: Boolean!) {
    createFeed(url: $url, fetchContent: $fetchContent) {
      ...FeedFragment
    }
  }
  ${o}
`,Ce=`
  mutation importFeeds($content: String!) {
    importFeeds(content: $content)
  }
`,we=`
  mutation relaunchApp {
    relaunchApp
  }
`,Te=`
  mutation openAccessibilitySettings {
    openAccessibilitySettings
  }
`,Ee=`
  mutation requestAccess($feature: AccessFeature!) {
    requestAccess(feature: $feature)
  }
`,De=`
  mutation deleteFeed($id: ID!) {
    deleteFeed(id: $id)
  }
`,Oe=`
  mutation updateFeed($id: ID!, $name: String!, $fetchContent: Boolean!) {
    updateFeed(id: $id, name: $name, fetchContent: $fetchContent) {
      ...FeedFragment
    }
  }
  ${o}
`,ke=`
  mutation syncFeeds($id: ID) {
    syncFeeds(id: $id)
  }
`,Ae=`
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
`,je=`
  mutation call($number: String!, $showDialer: Boolean!) {
    call(number: $number, showDialer: $showDialer)
  }
`,Me=`
  mutation setClipboard($text: String!) {
    setClipboard(text: $text)
  }
`,Ne=`
  mutation sendSms($number: String!, $body: String!, $attachmentPaths: [String!]! = [], $subscriptionId: Int, $requestId: String!) {
    sendSms(number: $number, body: $body, attachmentPaths: $attachmentPaths, subscriptionId: $subscriptionId, requestId: $requestId) {
      requestId
      requiresConfirmation
    }
  }
`,Pe=`
  mutation archiveSmsConversation($id: ID!) {
    archiveSmsConversation(id: $id)
  }
`,Fe=`
  mutation unarchiveSmsConversation($id: ID!) {
    unarchiveSmsConversation(id: $id)
  }
`,Ie=`
  mutation uninstallPackages($id: ID!) {
    uninstallPackages(ids: [$id])
  }
`,Le=`
  mutation installPackage($path: String!) {
    installPackage(path: $path) {
      id
      updatedAt
      isNew
    }
  }
`,Re=`
  mutation startScreenMirror($audio: Boolean!) {
    startScreenMirror(audio: $audio)
  }
`,ze=`
  mutation requestScreenMirrorAudio {
    requestScreenMirrorAudio
  }
`,Be=`
  mutation stopScreenMirror {
    stopScreenMirror
  }
`,Ve=`
  mutation setTempValue($key: String!, $value: String!) {
    setTempValue(key: $key, value: $value) {
      key
      value
    }
  }
`,He=`
  mutation deleteNotifications($ids: [ID!]!) {
    deleteNotifications(ids: $ids) {
      affectedCount
    }
  }
`,Ue=`
  mutation replyNotification($id: ID!, $actionIndex: Int!, $text: String!) {
    replyNotification(id: $id, actionIndex: $actionIndex, text: $text)
  }
`,We=`
  mutation deleteClipboardItems($query: String!) {
    deleteClipboardItems(query: $query) {
      affectedCount
    }
  }
`,Ge=`
  mutation updateScreenMirrorQuality($mode: ScreenMirrorMode!) {
    updateScreenMirrorQuality(mode: $mode)
  }
`,Ke=`
  mutation saveFeedEntriesToNotes($query: String!) {
    saveFeedEntriesToNotes(query: $query)
  }
`,qe=`
  mutation mergeChunks($fileId: String!, $totalChunks: Int!, $path: String!, $replace: Boolean!, $totalSize: Long!) {
    mergeChunks(fileId: $fileId, totalChunks: $totalChunks, path: $path, replace: $replace, totalSize: $totalSize) {
      status
      value
      mergedSize
      error
    }
  }
`,Je=`
  mutation mergeAppFileChunks($fileId: String!, $totalChunks: Int!, $fileName: String!, $totalSize: Long!) {
    mergeAppFileChunks(fileId: $fileId, totalChunks: $totalChunks, fileName: $fileName, totalSize: $totalSize) {
      status
      value
      mergedSize
      error
    }
  }
`,Ye=`
  mutation deleteChunks($fileId: String!) {
    deleteChunks(fileId: $fileId)
  }
`,Xe=`
  mutation startPomodoro($durationSec: Int!) {
    startPomodoro(durationSec: $durationSec) { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,Ze=`
  mutation stopPomodoro {
    stopPomodoro { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,Qe=`
  mutation pausePomodoro {
    pausePomodoro { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,$e=`mutation logout { logout }`,et=`
  mutation importBookmarks($content: String!) {
    importBookmarks(content: $content) { affectedCount }
  }
`,tt=`
  mutation addBookmarks($urls: [String!]!, $groupId: ID) {
    addBookmarks(urls: $urls, groupId: $groupId) {
      ...BookmarkFragment
    }
  }
  ${s}
`,nt=`
  mutation updateBookmark($id: ID!, $input: BookmarkInput!) {
    updateBookmark(id: $id, input: $input) {
      ...BookmarkFragment
    }
  }
  ${s}
`,rt=`
  mutation deleteBookmarks($ids: [ID!]!) {
    deleteBookmarks(ids: $ids) {
      affectedCount
    }
  }
`,it=`
  mutation recordBookmarkClick($id: ID!) {
    recordBookmarkClick(id: $id)
  }
`,at=`
  mutation createBookmarkGroup($name: String!) {
    createBookmarkGroup(name: $name) {
      ...BookmarkGroupFragment
    }
  }
  ${r}
`,ot=`
  mutation updateBookmarkGroup($id: ID!, $name: String!, $collapsed: Boolean!, $sortOrder: Int!) {
    updateBookmarkGroup(id: $id, name: $name, collapsed: $collapsed, sortOrder: $sortOrder) {
      ...BookmarkGroupFragment
    }
  }
  ${r}
`,st=`
  mutation deleteBookmarkGroup($id: ID!) {
    deleteBookmarkGroup(id: $id)
  }
`,ct=`
  mutation trashFiles($paths: [String!]!) {
    trashFiles(paths: $paths) { id status error completedPaths }
  }
`,lt=`
  mutation restoreFiles($paths: [String!]!) {
    restoreFiles(paths: $paths) { id status error completedPaths }
  }
`,ut=`
  mutation deleteFileTasks($query: String!) {
    deleteFileTasks(query: $query)
  }
`,dt=`
  mutation deleteFiles($paths: [String!]!) {
    deleteFiles(paths: $paths) { id status error completedPaths }
  }
`,ft=`
  mutation { importImageSearchModel }
`,pt=`
  mutation { enableImageSearch }
`,mt=`
  mutation { disableImageSearch }
`,ht=`
  mutation { cancelImageModelDownload }
`,gt=`
  mutation startImageIndex($force: Boolean) {
    startImageIndex(force: $force)
  }
`,_t=`
  mutation { cancelImageIndex }
`,vt=`
  mutation createContact($input: ContactInput!) {
    createContact(input: $input) {
      ...ContactFragment
    }
  }
  ${u}
`,yt=`
  mutation updateContact($id: ID!, $input: ContactInput!) {
    updateContact(id: $id, input: $input) {
      ...ContactFragment
    }
  }
  ${u}
`,bt=`
  mutation DeleteNote($query: String!) {
    deleteNotes(query: $query) {
      affectedCount
    }
  }
`,xt=`
  mutation deleteFeedEntry($query: String!) {
    deleteFeedEntries(query: $query) {
      affectedCount
    }
  }
`,St=`
  mutation removePref($key: String!) {
    removePref(key: $key)
  }
`,Ct=`
  mutation DeleteDbTableRows($table: String!, $keys: [JSON!]!) {
    deleteDbTableRows(table: $table, keys: $keys) { affectedCount }
  }
`,wt=`
  mutation StartDiscovery {
    startDiscovery
  }
`,Tt=`
  mutation StopDiscovery {
    stopDiscovery
  }
`,Et=`
  mutation PairDevice($peerId: ID!, $input: PairPeerInput!) {
    pairPeer(peerId: $peerId, input: $input)
  }
`,$=`
  mutation cancelPairing($peerId: ID!) {
    cancelPairing(peerId: $peerId)
  }
`,Dt=`
  mutation respondToPairing($peerId: ID!, $accepted: Boolean!) {
    respondToPairing(peerId: $peerId, accepted: $accepted)
  }
`,Ot=`
  mutation createDownload($input: DownloadInput!) {
    createDownload(input: $input) { id }
  }
`,kt=`
  mutation pauseDownload($id: ID!) { pauseDownload(id: $id) }
`,At=`
  mutation resumeDownload($id: ID!) { resumeDownload(id: $id) }
`,jt=`
  mutation retryDownload($id: ID!) { retryDownload(id: $id) }
`,Mt=`
  mutation pauseFileIndex($volumeId: ID) { pauseFileIndex(volumeId: $volumeId) }
`,Nt=`
  mutation resumeFileIndex($volumeId: ID) { resumeFileIndex(volumeId: $volumeId) }
`,Pt=`
  mutation stopFileIndex($volumeId: ID) { stopFileIndex(volumeId: $volumeId) }
`,Ft=`
  mutation formatDisk($id: ID!) {
    formatDisk(id: $id)
  }
`;export{Ce as $,Pt as $t,b as A,Y as At,q as B,B as Bt,_ as C,N as Cn,P as Ct,rt as D,ze as Dt,st as E,Ee as Et,ye as F,x as Ft,ne as G,m as Gt,ge as H,Ne as Ht,xt as I,jt as It,pt as J,wt as Jt,ce as K,Ve as Kt,De as L,te as Lt,We as M,Q as Mt,xe as N,At as Nt,be as O,Dt as Ot,Ct as P,Nt as Pt,et as Q,Tt as Qt,ut as R,Ke as Rt,me as S,ae as Sn,St,j as T,Ue as Tt,He as U,Me as Ut,bt as V,v as Vt,T as W,pe as Wt,Ft as X,Xe as Xt,V as Y,gt as Yt,g as Z,Re as Zt,S as _,h as _n,we as _t,le as a,J as an,Je as at,Ot as b,Ge as bn,ue as bt,je as c,Fe as cn,X as ct,$ as d,H as dn,kt as dt,Ze as en,ft as et,p as f,nt as fn,Mt as ft,at as g,yt as gn,de as gt,I as h,y as hn,R as ht,O as i,ct as in,$e as it,Ye as j,ve as jt,w as k,lt as kt,_t as l,Ie as ln,Te as lt,F as m,C as mn,it as mt,W as n,Ae as nn,Le as nt,ie as o,_e as on,qe as ot,G as p,ot as pn,Qe as pt,mt as q,fe as qt,tt as r,ke as rn,D as rt,Pe as s,Z as sn,L as st,A as t,Be as tn,ee as tt,ht as u,E as un,Et as ut,vt as v,Oe as vn,U as vt,oe as w,K as wt,Se as x,se as xn,re as xt,M as y,he as yn,k as yt,dt as z,z as zt};