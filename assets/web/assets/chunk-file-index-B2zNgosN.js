import{t as e}from"./chunk-gql-client-Bv9wB9Pb.js";import{ct as t}from"./chunk-http-WLuTyZ4T.js";var n=`query {
  fileIndexVolumes { id mountIds path isAvailable indexMode includedDirs excludedDirs lastScanAt lastScanStatus lastScanCount lastScanTotal }
  fileIndexDefaults { excludedDirs excludedNames excludedProfileDirs { profilesDir excludedDir exceptDirs } mediaExcludedDirSuffixes }
}`,r=`mutation($volumeId: ID!, $input: FileIndexVolumeInput!) {
  setFileIndexVolume(volumeId: $volumeId, input: $input)
}`;async function i(n,i=e()){let{id:a,indexMode:o,includedDirs:s,excludedDirs:c}=n,l=await i(r,{volumeId:a,input:{indexMode:o,includedDirs:s,excludedDirs:c}});if(l.errors?.length)throw t.fromGraphql(l.errors[0]);if(!l.data.setFileIndexVolume)throw Error(`Index configuration write refused`)}var a=`mutation($volumeId: ID) {
  rebuildFileIndex(volumeId: $volumeId)
}`;function o(e){return e.isAvailable&&(e.indexMode===`BLOCKLIST`||e.indexMode===`ALLOWLIST`&&e.includedDirs.length>0)}export{i,n,a as r,o as t};