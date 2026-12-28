// What differs between the systems. Each has one object, and nothing else in this package asks which system it is on.
// So a new one is a new object here, beside its archives in the release:
//
//   program, programFolder, usualFolders   the name of buddy, where this puts it, and where else it may be
//   programTarget, petTarget, ending, tar  the names of its archives, and what unpacks them
//   pet                                    where the pet is, once it is installed
//   petFiles(folder)                       what to put where, from the unpacked archive
//   places                                 all that this makes for the pet, to take it away again
//   addToMenu(), tidy()                    optional: what comes after the files are in place, with a sentence if it
//                                          failed, and after they are gone
//   foreignPet()                           what is at the place of the pet and is not the pet, or null
//   problems(folder)                       why the pet cannot run here yet, for the user
//   running(), stop(pet)                   every pet that runs, as { id, file }, and the end of one
//   start()                                a sentence if it cannot, else a function that gives why the pet has ended, or
//                                          null while it has not
//   howToStart, whyNoStart                 the same for the user, and what may stand in the way
//   loginEntry()                           takes away "Open at login"
//   webData, settings                      folders that the pet made: what it keeps for its page, and its settings
//   quoted(file), addToPath(folder)        for commands that the user will type, in shellName if it has to be one

import { Refusal } from '../say.js'
import { darwin } from './darwin.js'
import { linux } from './linux.js'
import { win32 } from './win32.js'

const SYSTEMS = { darwin, linux, win32 }

export function thisSystem(platform = process.platform, arch = process.arch) {
  const system = SYSTEMS[platform]?.(arch)
  if (!system) throw new Refusal(`There is no Buddy to download for ${platform} on ${arch}. You can build it: https://github.com/JinyangWang27/buddy`)
  return system
}
