import{i as e}from"./chunk-gql-client-D4exd6l9.js";import{ct as t}from"./chunk-http-CQ0NUPIp.js";import{_ as n}from"./chunk-reactivity.esm-bundler-3y4L_MAR.js";import{a as r,c as i,g as a,h as o,i as s,m as c,s as l,u,v as d,w as f}from"./chunk-fragments-QktaPh7B.js";function ee(r,i){let a=n(!1),o=[],s=i?[i]:[];async function c(n){a.value=!0;try{let i=await e(r.document,n,{dedupe:!1,...r.origin?{origin:!0}:{}});if(i.errors?.length)throw t.fromGraphql(i.errors[0]);for(let e of o)e(i);return i}catch(e){if(e instanceof t&&e.canceled)return;for(let t of s)t(e);return}finally{a.value=!1}}function l(e){return o.push(e),{off:()=>{let t=o.indexOf(e);t>=0&&o.splice(t,1)}}}function u(e){return s.push(e),{off:()=>{let t=s.indexOf(e);t>=0&&s.splice(t,1)}}}return{mutate:c,loading:a,onDone:l,onError:u}}async function te(e,t){return await e(t)!=null}var p=`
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
  mutation forwardChatItems($id: ID!, $targets: [String!]!, $note: String) {
    forwardChatItems(id: $id, targets: $targets, note: $note) {
      ...ChatItemFragment
    }
  }
  ${i}
`,_=`
  mutation sendChatItems($targets: [String!]!, $content: ChatContentInput!) {
    sendChatItems(targets: $targets, content: $content) {
      ...ChatItemFragment
    }
  }
  ${i}
`,v=`
  mutation deleteChatItem($id: ID!) {
    deleteChatItem(id: $id)
  }
`,y=`
  mutation deleteChatItems($query: String!) {
    deleteChatItems(query: $query) {
      affectedCount
    }
  }
`,b=`
  mutation retryChatItem($id: ID!) {
    retryChatItem(id: $id) {
      ...ChatItemFragment
    }
  }
  ${i}
`,x=`
  mutation createChatChannel($name: String!) {
    createChatChannel(name: $name) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,S=`
  mutation updateChatChannel($id: ID!, $name: String!) {
    updateChatChannel(id: $id, name: $name) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,C=`
  mutation deleteChatChannel($id: ID!) {
    deleteChatChannel(id: $id)
  }
`,w=`
  mutation deletePeer($peerId: ID!) {
    deletePeer(peerId: $peerId)
  }
`,T=`
  mutation unpairPeer($peerId: ID!) {
    unpairPeer(peerId: $peerId)
  }
`,E=`
  mutation leaveChatChannel($id: ID!) {
    leaveChatChannel(id: $id)
  }
`,D=`
  mutation addChatChannelMember($id: ID!, $peerId: ID!) {
    addChatChannelMember(id: $id, peerId: $peerId) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,O=`
  mutation removeChatChannelMember($id: ID!, $peerId: ID!) {
    removeChatChannelMember(id: $id, peerId: $peerId) {
      ...ChatChannelFragment
    }
  }
  ${l}
`,k=`
  mutation acceptChatChannelInvite($id: ID!) {
    acceptChatChannelInvite(id: $id)
  }
`,A=`
  mutation declineChatChannelInvite($id: ID!) {
    declineChatChannelInvite(id: $id)
  }
`,j=`
  mutation createDir($path: String!) {
    createDir(path: $path) {
      ...FileFragment
    }
  }
  ${a}
`,M=`
  mutation writeTextFile($path: String!, $content: String!, $overwrite: Boolean!) {
    writeTextFile(path: $path, content: $content, overwrite: $overwrite) {
      ...FileFragment
    }
  }
  ${a}
`,N=`
  mutation renameFile($path: String!, $name: String!) {
    renameFile(path: $path, name: $name)
  }
`,P=`
  mutation copyFileToDirectory($src: String!, $directory: String!, $name: String!) {
    copyFileToDirectory(src: $src, directory: $directory, name: $name)
  }
`,F=`
  mutation copyFiles($src: [String!]!, $dst: String!) {
    copyFiles(src: $src, dst: $dst) { status error completedPaths }
  }
`,I=`
  mutation moveFiles($src: [String!]!, $dst: String!) {
    moveFiles(src: $src, dst: $dst) { status error completedPaths }
  }
`,L=`
  mutation recordMediaPlay($mediaId: ID!, $type: PlaybackType!, $positionMs: Long!) {
    recordMediaPlay(mediaId: $mediaId, type: $type, positionMs: $positionMs)
  }
`,R=`
  mutation saveMediaPlayProgress($mediaId: ID!, $type: PlaybackType!, $positionMs: Long!) {
    saveMediaPlayProgress(mediaId: $mediaId, type: $type, positionMs: $positionMs)
  }
`,z=`
  mutation selectAudio($mediaId: ID!) {
    selectAudio(mediaId: $mediaId) {
      mediaId
    }
  }
`,B=`
  mutation enqueueAndSelectAudio($mediaId: ID!, $query: String!) {
    addAudioToQueue(query: $query)
    selectAudio(mediaId: $mediaId) {
      mediaId
    }
  }
`,V=`
  mutation updateAudioPlayMode($mode: MediaPlayMode!) {
    updateAudioPlayMode(mode: $mode)
  }
`,H=`
  mutation removeAudioFromQueue($mediaId: ID!) {
    removeAudioFromQueue(mediaId: $mediaId)
  }
`,U=`
  mutation addAudioToQueue($query: String!) {
    addAudioToQueue(query: $query)
  }
`,W=`
  mutation clearAudioQueue {
    clearAudioQueue
  }
`,G=`
  mutation reorderAudioQueue($mediaIds: [ID!]!) {
    reorderAudioQueue(mediaIds: $mediaIds)
  }
`,K=`
  mutation deleteMediaItems($type: MediaDataType!, $query: String!) {
    deleteMediaItems(type: $type, query: $query) {
      affectedCount
      confirmationId
    }
  }
`,q=`
  mutation trashMediaItems($type: MediaDataType!, $query: String!) {
    trashMediaItems(type: $type, query: $query) {
      affectedCount
    }
  }
`,J=`
  mutation restoreMediaItems($type: MediaDataType!, $query: String!) {
    restoreMediaItems(type: $type, query: $query) {
      affectedCount
    }
  }
`,Y=`
  mutation moveMediaItems($type: MediaDataType!, $query: String!, $destDir: String!) {
    moveMediaItems(type: $type, query: $query, destDir: $destDir) {
      affectedCount
    }
  }
`,X=`
  mutation trashSms($query: String!) {
    trashSms(query: $query) {
      affectedCount
    }
  }
`,Z=`
  mutation restoreSms($query: String!) {
    restoreSms(query: $query) {
      affectedCount
    }
  }
`,Q=`
  mutation deleteSms($query: String!) {
    deleteSms(query: $query) {
      affectedCount
    }
  }
`,ne=`
  mutation removeFromTags($type: DataType!, $tagIds: [ID!]!, $query: String!) {
    removeFromTags(type: $type, tagIds: $tagIds, query: $query)
  }
`,re=`
  mutation addToTags($type: DataType!, $tagIds: [ID!]!, $query: String!) {
    addToTags(type: $type, tagIds: $tagIds, query: $query)
  }
`,ie=`
  mutation updateTagRelations($type: DataType!, $keys: [String!]!, $addTagIds: [ID!]!, $removeTagIds: [ID!]!) {
    updateTagRelations(type: $type, keys: $keys, addTagIds: $addTagIds, removeTagIds: $removeTagIds)
  }
`,ae=`
  mutation createTag($type: DataType!, $name: String!) {
    createTag(type: $type, name: $name) {
      ...TagFragment
    }
  }
  ${f}
`,oe=`
  mutation updateTag($id: ID!, $name: String!) {
    updateTag(id: $id, name: $name) {
      ...TagFragment
    }
  }
  ${f}
`,se=`
  mutation deleteTag($id: ID!) {
    deleteTag(id: $id)
  }
`,ce=`
  mutation addFavoriteFolder($rootPath: String!, $fullPath: String!) {
    addFavoriteFolder(rootPath: $rootPath, fullPath: $fullPath) {
      rootPath
      fullPath
    }
  }
`,le=`
  mutation removeFavoriteFolder($fullPath: String!) {
    removeFavoriteFolder(fullPath: $fullPath) {
      rootPath
      fullPath
      alias
    }
  }
`,ue=`
  mutation refreshVolumeSizes {
    refreshVolumeSizes
  }
`,de=`
  mutation setVolumeName($id: ID!, $name: String!) {
    setVolumeName(id: $id, name: $name)
  }
`,fe=`
  mutation setFavoriteFolderAlias($fullPath: String!, $alias: String!) {
    setFavoriteFolderAlias(fullPath: $fullPath, alias: $alias) {
      rootPath
      fullPath
      alias
    }
  }
`,pe=`
  mutation createNote($input: NoteInput!) {
    createNote(input: $input) {
      ...NoteFragment
    }
  }
  ${d}
`,me=`
  mutation updateNote($id: ID!, $input: NoteInput!) {
    updateNote(id: $id, input: $input) {
      ...NoteFragment
    }
  }
  ${d}
`,he=`
  mutation deleteNotes($query: String!) {
    deleteNotes(query: $query) {
      affectedCount
    }
  }
`,ge=`
  mutation trashNotes($query: String!) {
    trashNotes(query: $query) {
      affectedCount
    }
  }
`,_e=`
  mutation restoreNotes($query: String!) {
    restoreNotes(query: $query) {
      affectedCount
    }
  }
`,ve=`
  mutation deleteFeedEntries($query: String!) {
    deleteFeedEntries(query: $query) {
      affectedCount
    }
  }
`,ye=`
  mutation deleteCalls($query: String!) {
    deleteCalls(query: $query) {
      affectedCount
    }
  }
`,be=`
  mutation deleteContacts($query: String!) {
    deleteContacts(query: $query) {
      affectedCount
    }
  }
`,xe=`
  mutation createFeed($url: String!, $fetchContent: Boolean!) {
    createFeed(url: $url, fetchContent: $fetchContent) {
      ...FeedFragment
    }
  }
  ${o}
`,Se=`
  mutation importFeeds($content: String!) {
    importFeeds(content: $content)
  }
`,Ce=`
  mutation relaunchApp {
    relaunchApp
  }
`,we=`
  mutation openAccessibilitySettings {
    openAccessibilitySettings
  }
`,Te=`
  mutation requestAccess($feature: AccessFeature!) {
    requestAccess(feature: $feature)
  }
`,Ee=`
  mutation deleteFeed($id: ID!) {
    deleteFeed(id: $id)
  }
`,De=`
  mutation updateFeed($id: ID!, $name: String!, $fetchContent: Boolean!) {
    updateFeed(id: $id, name: $name, fetchContent: $fetchContent) {
      ...FeedFragment
    }
  }
  ${o}
`,Oe=`
  mutation syncFeeds($id: ID) {
    syncFeeds(id: $id)
  }
`,ke=`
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
`,Ae=`
  mutation call($number: String!, $showDialer: Boolean!) {
    call(number: $number, showDialer: $showDialer)
  }
`,je=`
  mutation setClipboard($text: String!) {
    setClipboard(text: $text)
  }
`,Me=`
  mutation sendSms($number: String!, $body: String!, $attachmentPaths: [String!]! = [], $subscriptionId: Int, $requestId: String!) {
    sendSms(number: $number, body: $body, attachmentPaths: $attachmentPaths, subscriptionId: $subscriptionId, requestId: $requestId) {
      requestId
      requiresConfirmation
    }
  }
`,Ne=`
  mutation archiveSmsConversation($id: ID!) {
    archiveSmsConversation(id: $id)
  }
`,Pe=`
  mutation unarchiveSmsConversation($id: ID!) {
    unarchiveSmsConversation(id: $id)
  }
`,Fe=`
  mutation uninstallPackages($id: ID!) {
    uninstallPackages(ids: [$id])
  }
`,Ie=`
  mutation installPackage($path: String!) {
    installPackage(path: $path) {
      id
      updatedAt
      isNew
    }
  }
`,Le=`
  mutation startScreenMirror($audio: Boolean!) {
    startScreenMirror(audio: $audio)
  }
`,Re=`
  mutation requestScreenMirrorAudio {
    requestScreenMirrorAudio
  }
`,ze=`
  mutation stopScreenMirror {
    stopScreenMirror
  }
`,Be=`
  mutation setTempValue($key: String!, $value: String!) {
    setTempValue(key: $key, value: $value) {
      key
      value
    }
  }
`,Ve=`
  mutation deleteNotifications($ids: [ID!]!) {
    deleteNotifications(ids: $ids) {
      affectedCount
    }
  }
`,He=`
  mutation replyNotification($id: ID!, $actionIndex: Int!, $text: String!) {
    replyNotification(id: $id, actionIndex: $actionIndex, text: $text)
  }
`,Ue=`
  mutation deleteClipboardItems($query: String!) {
    deleteClipboardItems(query: $query) {
      affectedCount
    }
  }
`,We=`
  mutation updateScreenMirrorQuality($mode: ScreenMirrorMode!) {
    updateScreenMirrorQuality(mode: $mode)
  }
`,Ge=`
  mutation saveFeedEntriesToNotes($query: String!) {
    saveFeedEntriesToNotes(query: $query)
  }
`,Ke=`
  mutation mergeChunks($fileId: String!, $totalChunks: Int!, $path: String!, $replace: Boolean!, $totalSize: Long!) {
    mergeChunks(fileId: $fileId, totalChunks: $totalChunks, path: $path, replace: $replace, totalSize: $totalSize) {
      status
      value
      mergedSize
      error
    }
  }
`,qe=`
  mutation mergeAppFileChunks($fileId: String!, $totalChunks: Int!, $fileName: String!, $totalSize: Long!) {
    mergeAppFileChunks(fileId: $fileId, totalChunks: $totalChunks, fileName: $fileName, totalSize: $totalSize) {
      status
      value
      mergedSize
      error
    }
  }
`,Je=`
  mutation deleteChunks($fileId: String!) {
    deleteChunks(fileId: $fileId)
  }
`,Ye=`
  mutation startPomodoro($durationSec: Int!) {
    startPomodoro(durationSec: $durationSec) { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,Xe=`
  mutation stopPomodoro {
    stopPomodoro { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,Ze=`
  mutation pausePomodoro {
    pausePomodoro { date completedCount currentRound timeLeftSec totalTimeSec isRunning isPaused state }
  }
`,Qe=`mutation logout { logout }`,$e=`
  mutation importBookmarks($content: String!) {
    importBookmarks(content: $content) { affectedCount }
  }
`,et=`
  mutation addBookmarks($urls: [String!]!, $groupId: ID) {
    addBookmarks(urls: $urls, groupId: $groupId) {
      ...BookmarkFragment
    }
  }
  ${s}
`,tt=`
  mutation updateBookmark($id: ID!, $input: BookmarkInput!) {
    updateBookmark(id: $id, input: $input) {
      ...BookmarkFragment
    }
  }
  ${s}
`,nt=`
  mutation deleteBookmarks($ids: [ID!]!) {
    deleteBookmarks(ids: $ids) {
      affectedCount
    }
  }
`,rt=`
  mutation recordBookmarkClick($id: ID!) {
    recordBookmarkClick(id: $id)
  }
`,it=`
  mutation createBookmarkGroup($name: String!) {
    createBookmarkGroup(name: $name) {
      ...BookmarkGroupFragment
    }
  }
  ${r}
`,at=`
  mutation updateBookmarkGroup($id: ID!, $name: String!, $collapsed: Boolean!, $sortOrder: Int!) {
    updateBookmarkGroup(id: $id, name: $name, collapsed: $collapsed, sortOrder: $sortOrder) {
      ...BookmarkGroupFragment
    }
  }
  ${r}
`,ot=`
  mutation deleteBookmarkGroup($id: ID!) {
    deleteBookmarkGroup(id: $id)
  }
`,st=`
  mutation trashFiles($paths: [String!]!) {
    trashFiles(paths: $paths) { status error completedPaths }
  }
`,ct=`
  mutation restoreFiles($paths: [String!]!) {
    restoreFiles(paths: $paths) { status error completedPaths }
  }
`,lt=`
  mutation deleteFileTasks($query: String!) {
    deleteFileTasks(query: $query)
  }
`,ut=`
  mutation deleteFiles($paths: [String!]!) {
    deleteFiles(paths: $paths) { status error completedPaths }
  }
`,dt=`
  mutation { importImageSearchModel }
`,ft=`
  mutation { enableImageSearch }
`,pt=`
  mutation { disableImageSearch }
`,mt=`
  mutation { cancelImageModelDownload }
`,ht=`
  mutation startImageIndex($force: Boolean) {
    startImageIndex(force: $force)
  }
`,gt=`
  mutation { cancelImageIndex }
`,_t=`
  mutation createContact($input: ContactInput!) {
    createContact(input: $input) {
      ...ContactFragment
    }
  }
  ${u}
`,vt=`
  mutation updateContact($id: ID!, $input: ContactInput!) {
    updateContact(id: $id, input: $input) {
      ...ContactFragment
    }
  }
  ${u}
`,yt=`
  mutation DeleteNote($query: String!) {
    deleteNotes(query: $query) {
      affectedCount
    }
  }
`,$=`
  mutation deleteFeedEntry($query: String!) {
    deleteFeedEntries(query: $query) {
      affectedCount
    }
  }
`,bt=`
  mutation removePref($key: String!) {
    removePref(key: $key)
  }
`,xt=`
  mutation DeleteDbTableRows($table: String!, $keys: [JSON!]!) {
    deleteDbTableRows(table: $table, keys: $keys) { affectedCount }
  }
`,St=`
  mutation StartDiscovery {
    startDiscovery
  }
`,Ct=`
  mutation StopDiscovery {
    stopDiscovery
  }
`,wt=`
  mutation PairDevice($peerId: ID!, $input: PairPeerInput!) {
    pairPeer(peerId: $peerId, input: $input)
  }
`,Tt=`
  mutation cancelPairing($peerId: ID!) {
    cancelPairing(peerId: $peerId)
  }
`,Et=`
  mutation respondToPairing($peerId: ID!, $accepted: Boolean!) {
    respondToPairing(peerId: $peerId, accepted: $accepted)
  }
`,Dt=`
  mutation createDownload($input: DownloadInput!) {
    createDownload(input: $input) { id }
  }
`,Ot=`
  mutation pauseDownload($id: ID!) { pauseDownload(id: $id) }
`,kt=`
  mutation resumeDownload($id: ID!) { resumeDownload(id: $id) }
`,At=`
  mutation retryDownload($id: ID!) { retryDownload(id: $id) }
`,jt=`
  mutation pauseFileIndex($volumeId: ID) { pauseFileIndex(volumeId: $volumeId) }
`,Mt=`
  mutation resumeFileIndex($volumeId: ID) { resumeFileIndex(volumeId: $volumeId) }
`,Nt=`
  mutation stopFileIndex($volumeId: ID) { stopFileIndex(volumeId: $volumeId) }
`,Pt=`
  mutation formatDisk($id: ID!) {
    formatDisk(id: $id)
  }
`;export{Se as $,Nt as $t,y as A,J as At,K as B,z as Bt,ae as C,N as Ct,ye as D,Re as Dt,nt as E,Te as Et,ve as F,b as Ft,Q as G,m as Gt,he as H,Me as Ht,$ as I,At as It,ft as J,St as Jt,se as K,Be as Kt,Ee as L,te as Lt,Ue as M,Z as Mt,be as N,kt as Nt,C as O,Et as Ot,xt as P,Mt as Pt,$e as Q,Ct as Qt,lt as R,Ge as Rt,pe as S,M as Sn,bt as St,ot as T,He as Tt,Ve as U,je as Ut,yt as V,_ as Vt,w as W,fe as Wt,Pt as X,Ye as Xt,B as Y,ht as Yt,g as Z,Le as Zt,x as _,De as _n,Ce as _t,ce as a,q as an,qe as at,Dt as b,oe as bn,le as bt,Ae as c,Pe as cn,Y as ct,Tt as d,V as dn,Ot as dt,Xe as en,dt as et,p as f,tt as fn,jt as ft,it as g,h as gn,ue as gt,F as h,vt as hn,L as ht,D as i,st as in,Qe as it,Je as j,_e as jt,v as k,ct as kt,gt as l,Fe as ln,we as lt,P as m,S as mn,rt as mt,U as n,ke as nn,Ie as nt,re as o,ge as on,Ke as ot,W as p,at as pn,Ze as pt,pt as q,de as qt,et as r,Oe as rn,E as rt,Ne as s,X as sn,I as st,k as t,ze as tn,ee as tt,mt as u,T as un,wt as ut,_t as v,me as vn,H as vt,A as w,G as wt,xe as x,ie as xn,ne as xt,j as y,We as yn,O as yt,ut as z,R as zt};